# CLI reference

Run Sash in the directory you want to check. Its canonical path binds each
saved observation. Use an absolute executable path or an explicit relative path
if your machine already has a command named `sash`. Do not replace a system tool.

## Export a private writer skill

On Windows, `sash guide --agent writer --local-paths --skill` prints a
personal `SKILL.md` preview. Use `--lang zh` for Chinese. With
`--ascii-json`, read the Markdown from `guide`. The command requires
a paired release build and checks the adjacent writer without running it.
It does not save the file or change any project settings.

If the CLI reports `skill_requires_local_writer`, use both
`--agent writer` and `--local-paths`. For `skill_requires_package`,
use a verified Windows package or omit `--skill` for a plain guide.
See [private setup and removal](agents.md#optional-personal-skill).

## Read different ranges together

Version 0.14.0 accepts up to 16 `--range PATH:START[-END][:ENCODING]`
arguments. Each selects one line or an inclusive range. Quote the whole
argument when the path contains spaces or shell punctuation.

```powershell
sash read --range 'src/lib.rs:31-44' --range '旧 [2].ini:7:gbk' --range 'src/lib.rs:82-91' --ascii-json
```

For a shared starting point, use `sash read a.txt b.txt --start 4 --lines 8`.
The defaults are line 1 and 100 lines. Choose either paths with shared
options or individual ranges. Each item returns its full-file SHA-256,
actual first and last line, encoding, text, next line and any issue.
Repeated paths share one file read. Replies preserve request order and
duplicates. A batch is limited to 32 KiB of JSON-escaped text, 8 KiB of
escaped paths and 2,000 lines per item. Check `complete` and each `issue`.
An item can be partial while another succeeds. `next_line` also appears
when a requested page was complete but more lines exist.

Starting in 0.32.0, a failed UTF-8 decode adds `invalid_utf8_at`
to the item. It marks the start of the first invalid sequence in the
whole file, even outside the requested lines. Count bytes from zero,
including the BOM. For example, a byte `FF` after UTF-8 `键=` is at
offset 4, or 7 with a UTF-8 BOM. The item returns empty text and the
batch stays incomplete. A valid U+FFFD is preserved. Check `issue`
even when the offset is absent.

### Fit a page to the JSON reply

Starting in [0.28.0](releases/v0.28.0.md), use `--page-bytes` when
the host can receive a known number of bytes per reply. The 0.27.0
download only offers fixed line counts. This command allows 16 KiB
for the JSON reply. Run it from a trusted Git root.

```powershell
sash find OLD --also NEW --path config/a.ini --path config/b.ini --review --brief --read-paths --page-bytes 16384 --ascii-json
```

Check the exit code, the [entire review](#read-named-files-with-a-review)
and every read item. Suppose only `config/b.ini` has a `next_line` and
its value is 137. Replace `ID` with `proposal.id` in the next command.

```powershell
sash read config/b.ini --start 137 --if-unchanged ID --page-bytes 16384 --ascii-json
```

Pass only paths that have more lines. On a successful page they share
one continuation line. Repeat until every `next_line` is null. Compare
the baseline ID and full-file hashes before joining text. If a guard
fails or the host clips a reply, stop before proposing an edit.

- `--page-bytes N` implies JSON. Choose at least 512 bytes. Use it with
  explicit paths on `read` or `find --review --read-paths`. Version 0.29.0
  also supports [`--read-matches`](#read-files-discovered-by-a-review).
  `--page-bytes` replaces `--lines` and conflicts with `--range`. The usual default
  of 100 lines applies when neither page option is set.
- Sash chooses the same line count for all paths, up to 2,000 each,
  keeping whole lines and the shared 32 KiB text limit. A shorter file
  ends at EOF. A successful page can still have a `next_line`.
  Review rows and optional `--changes` results stay intact.
- The cap measures the complete JSON object after argument parsing,
  including IDs, exit codes, paths and any `--ascii-json` escapes.
  Allow extra room for the final newline, host framing and transcoding.
  Token limits are separate. Usage errors and help are outside the cap.
- When even a one-line page or the rest of the report cannot fit,
  `page_too_small` gives `required_bytes` for the reduced reply and
  `source_cli_exit` for the original observation. Exit is 2, or 3 for
  an underlying error. No partial proposal is returned. An ID alone
  cannot substitute for a review. Increase the budget if the host allows,
  or request the inventory and text separately. Preserve the intended
  review scope.
- If the first lines together exceed the built-in 32 KiB text limit,
  `output_limit` can leave the continuation at the starting line.
  Read fewer files together. A single `line_too_long` can also be
  detected while looking ahead. Check issues before following any
  continuation. Never retry the same request without progress.

### Read files and check changes together

In 0.25.0 or later, add `--changes` when you need both
file contents and the repository's staged and unstaged paths. Run this
at the root of a trusted checkout. The command reads the selected lines,
then runs the same repository-wide inventory as `sash changes`. Even a
failed read can run Git. Ordinary `read` and MCP reads stay independent
of the inventory. On 0.24.0, run the two commands separately.

```powershell
sash read config/a.ini config/b.ini --changes --ascii-json
sash read --range 'src/lib.rs:31-44' --changes --ascii-json
```

The option implies JSON. A `read_changes` reply contains the full `read`
and `changes` results, each with its own `cli_exit`. Check both even on
failure. For example, outside a Git root the file lines may still be
available in `read.items` when `changes.error` is `git_root_required`.

| Exit | Meaning |
|---|---|
| 0 | Both requests completed. Check `read.items[].next_line` for later pages and `changes.clean` for a clean tree. |
| 2 | At least one observation has gaps. Check item issues and `changes.issues`. |
| 3 | A request failed. Invalid arguments or a failure to resolve the workspace can return just one error before either request starts. |

The outer `complete` is true only for exit 0. The two observations can
see different moments. Use `verify` or a verified writer receipt to
check an edit against its baseline. If your host clips long replies,
request fewer lines or collect the two reports separately.

### Require unchanged bytes

To expand a hit from a saved working-tree search, supply
`--if-unchanged ID` with either form. Sash inherits the saved encoding
rules. Omit all explicit encodings. Use the relative spelling from the
search. Windows separators and leading `./` are normalized.

```powershell
$base = sash find OLD --scope working --encoding '**/*.ini=gbk' --ascii-json | ConvertFrom-Json
if (!$base.id -or !$base.complete) { throw 'Review the search.' }
sash read --if-unchanged $base.id --range 'src/lib.rs:31-44' --range '旧 [2].ini:7' --ascii-json
```

The reply includes `baseline_id`. A changed file (`changed_since_search`),
an unresolved issue for that path (`search_gap`) or a file missing from the
saved inventory (`not_in_search`) returns no text for that item. Review
the original scope or search again. A partial batch exits 2. Invalid
combinations, incompatible IDs and missing records fail the request.
The comparison covers the requested files at read time. It does not lock
them, recheck the search inventory or certify a later edit. Use `show` for
historical excerpts and `verify` after editing.

## Reading an observation

When an agent already captures stdout, run the read directly.

~~~powershell
sash read '文档.txt' --ascii-json
~~~

Some restricted Windows hosts deny access to a .NET pipe when PowerShell
assigns native output to a variable or pipes it to a cmdlet. If that
happens, omit the assignment and output pipeline for the read. Inspect the
JSON in the command result. Keep the same arguments and access settings.
If a write may have started, inspect the files and staging before deciding
what to do next. Never repeat a write just to recover its output.

Use `--json` with a UTF-8 reader. If PowerShell decodes a native pipe
using another code page, choose `--ascii-json` on the first call.
Both return the same JSON values. ASCII mode escapes non-ASCII text,
so even a legacy pipe can carry Chinese paths and supplementary
characters into `ConvertFrom-Json`. It can increase response size.

~~~powershell
$page = sash read '文档.txt' --ascii-json | ConvertFrom-Json
$page.items[0].text
~~~

This global flag implies JSON and can accompany `--compact`. It also
applies to JSON errors. It does not change file decoding, saved bytes,
arguments, child streams or MCP messages. Use `output --raw` separately
to retrieve retained bytes. A shell can still change arguments before
Sash starts. See [argument handoff](run.md).

```powershell
sash doctor --json
sash find OLD_FLAG --scope tracked --encoding 'legacy/*.ini=gbk' --context 1 --limit 10 --json
sash show RESULT_ID --page 2 --json
sash verify RESULT_ID --expect absent --json
```

Ask for a later page only when `has_more` is true and the first result
has a non-null `id`. Use that ID in place of `RESULT_ID`. If the ID is
missing, narrow the search or run it again with storage enabled.
By default, `show` displays the original text. A file on the
requested page that differs or cannot be checked appears in `stale_paths`.
An unchanged page says nothing about paths outside that page.

| Field | Meaning |
| --- | --- |
| `boundary` | Search starting point in 0.7.0 or later. Values are `git_root`, `git_subdirectory`, `directory` or `fixed_commit`. Null for older records or a rejected selection. |
| `observation` | `single_pass` for a quick working-tree scan, `rechecked` for the second read and listing, `fixed_commit` for Git objects. Older records can report null. |
| `complete`, `issues` | Search coverage. The first 100 gaps are shown with their paths and reasons. |
| `total`, `retained`, `capture_complete` | Observed count, retained occurrences and whether all occurrences fit. |
| `page`, `has_more` | Current one-based page and whether another retained page exists. |
| `hits` | One-based line and Unicode scalar column. Zero-based half-open original byte ranges include BOM bytes in the offset. |
| `confirmed` | During verification, matches confirmed by a second content read and final listing, or matches in the fixed Git objects. |
| `delta` | Per-file count differences on comparable paths. Up to 50 changed files are shown. Moving text within a file can leave its count unchanged. |
| `started_ms`, `ended_ms` | Observation interval in Unix milliseconds. A working tree can change between any two reads. |

`doctor` checks a Sash child and reports filenames found on PATH. It cannot
certify the parent shell, installed tools, aliases or a different agent session.

### Check the current shell invocation

In 0.9.0 or later, copy this fixed PowerShell sample exactly. Use
it once when checking an unfamiliar setup or after changing providers.
Do not substitute real inputs or secrets.

```powershell
sash doctor --json --handoff -- a '' b '{"x":"a b"}' c '中文' d 'path with space\'
```

The markers isolate four arguments. Read `handoff.empty`, `handoff.json`,
`handoff.unicode` and `handoff.trailing_backslash`. Each flag compares
what Sash actually received with the corresponding sample. A later flag
can still be true if an earlier value was split or dropped.

- Exit 0 means this sample and the native Sash child probe passed.
- Exit 2 means a mismatch or a failed native probe. Check `native_probe`
  separately, then review [argument sources](run.md#choose-the-argument-source).
  On Windows, if the native probe passed and `handoff.json` is false,
  check the sample spelling. Even a correct match count can hide lost quotes.
  For a literal rename, [send both terms together](edit-host.md#preserve-double-quotes-in-a-rename)
  and check the decoded terms and each original row before approving any write.
- Exit 3 with `invalid_handoff_sample` means the markers or command
  structure were invalid. Copy the example from `sash doctor --help`.

The check runs no other shell and reports no received values. It cannot
tell a mistyped sample from a change made by the shell. `parent_shell`
stays null. Other executables can parse the same command line differently.

## Hit positions

Starting in 0.38.0, use `--locations` on `find` and `show` to
collect coordinates without quoting matching lines or their context.

```powershell
sash find OLD --also NEW --scope tracked --locations --ascii-json
# Only if has_more is true and the command returned a result ID
sash show RESULT_ID --page 2 --locations --ascii-json
```

The CLI requests JSON automatically. Each hit contains the path, zero-based
pattern index, one-based line and one-based Unicode scalar column. The query,
paths and issues are still visible. The original hits, including source text,
are saved locally. Use `find --locations --no-store` to skip storage if you
do not need later pages. A normal `show` can still read text saved earlier.

Check `complete` for unreadable files, `capture_complete` for retained hits
and both `has_more` and `id` before requesting the next page.
For a selected pattern, inspect
`hit_capture_complete` for that selection. A last page can still belong to
an incomplete search. Inspect `stale_paths` on each saved page. Use
`verify` to check the current tree. Position output does not authorize an
edit and cannot be combined with `--compact`, `--context`, `--plan` or `--review`.

## Compact replies

In 0.8.0 or later, `--compact` on `find` or `verify` requests JSON.
Use it when you want to read and edit the matching lines first.

```powershell
$start = sash find OLD_FLAG --also NEW_FLAG --compact | ConvertFrom-Json
$start.baseline
$start.hits
# After the intended literal edits, use the saved ID.
$check = sash verify $start.id --exact-replacement --compact | ConvertFrom-Json
$check | Select-Object cli_exit, verdict, complete, replacement, issues
# Optional detail from this recheck, including hashes and byte offsets.
sash show $check.id --page 1 --json
```

Check the ID and coverage before continuing. Only a complete saved
observation qualifies. A compact search retains the matching line, path,
line and column, pattern, encoding, clipping and any surrounding lines.
It omits hashes, byte offsets and empty context arrays.

On a complete, saved pass, verification returns `hits: []` and counts
the hidden hits **on this page** in `omitted_hits`. Read `total`, `counts`,
`capture_complete` and the checks or replacement details to understand
the result. Start at page 1 of the **new ID** to see the retained hits.
The original query, pagination and local plaintext storage are unchanged.

If coverage is incomplete, a check fails, the verdict is unknown or
the result was unsaved, `compact: false` indicates normal detail. This
also applies to a presence check that passed despite a gap. Plain
`--json` always requests the full format. See [response sizes](../evals/README.md#compact-replies).

## Literal suffixes

Starting in 0.19.0, repeat `--suffix` to include any of the specified
endings at any depth inside the selected paths. Matching is case-sensitive.
`.env` includes both `.env` and `app.env`. Use `-g '.env'` for only the
exact name. A compound suffix such as `.d.ts` must match in full.

```powershell
sash find OLD --also NEW --path services --suffix .env --suffix .ini --encoding-path services/legacy=gbk --review --ascii-json
```

Supply the leading dot, with no wildcard, path separator, whitespace or
trailing dot. Use `--suffix` or `--glob` within one query. The query saves
the equivalent `globs` array, here `["*.env","*.ini"]`, with the same
limits. [Literal encoding paths](encoding.md#literal-files-and-directories)
only affect decoding. Check the selection and coverage before editing.

## File globs

In 0.7.0 or later, quote file patterns and give them to Sash with
`-g` or `--glob`. This works in Windows PowerShell and PowerShell 7
without relying on shell expansion. The [MCP equivalent](mcp.md) is
`"globs":["src/**/*.rs"]`.

```powershell
sash find OLD_FLAG --also NEW_FLAG -g 'src/**/*.rs' -g 'docs/*.md' --json
sash verify RESULT_ID --expect-all absent,present --json
```

| Selection | Includes |
| --- | --- |
| `-g '*.rs'` | Rust file names at any depth, including at the root |
| `-g './*.rs'` | Rust files directly under the starting directory |
| `-g 'src/*.rs'` | Direct children of `src` |
| `-g 'src/**/*.rs'` | Direct and nested matches under `src` |
| `--path src -g '*.rs' -g '*.toml'` | Either file type within the literal `src` subtree |
| `--path src -g '*.env'` | `src/.env`, `src/app.env` and nested suffix matches |
| `-g 'src/**/.env'` | Only files named exactly `.env` under `src` |
| `--path 'docs/[v2].md'` | One literal name, including both brackets |

Check that the selection matches the task. A single glob ending with a
literal dotfile name returns `hint_code: literal_dotfile` in 0.8.0 or
later. It can match real files and still miss the suffix you meant.
The hint never expands the search. If a different set is needed, capture
a new baseline before editing. The same rule applies to MCP `globs`.

In file and encoding globs, `?` matches one UTF-8 byte and bracket
classes also operate on bytes. The pattern `??.csv` selects `ab.csv`
and skips `周末.csv`. The two Chinese characters occupy six bytes.
Even a complete result can cover just the first file. Version 0.33.1
can return `hint_code: byte_glob` when a pattern uses these
operators. A more specific hint such as an ambiguous encoding takes
priority. Check [literal names and decoders](encoding.md#multibyte-filenames)
before approving changes. Saved queries retain their original scope.

Globs are case-sensitive, use forward slashes and match files in the
selected scope. Repeated globs form a union. A file matching twice is read
once per scan. Each literal path still needs a candidate. An empty selection
is inconclusive. A link or submodule that could hide a matching descendant
can leave a gap. Globs cannot include ignored files in Git modes or override
directory exclusions. A tracked file is still eligible if later ignored.

Use at most 64 positive globs, 4,096 UTF-8 bytes per pattern and 16 KiB
in total. Empty components, absolute paths, backslashes, `..` components,
colons and leading `!` are rejected. Encoding rules keep their own
root-relative matching semantics. A new matching file is included on
verification. A previously selected file moved outside the filter leaves
a gap. Older Sash versions reject IDs with file globs. Upgrade the reader
before sharing these IDs between CLI and MCP.

## Scope and text

Check `boundary` together with `query.scope`, path filters and `complete`.
For example, a complete search in `src` with `git_subdirectory` can miss
a reference in a sibling directory. To check the whole working tree,
start a new query from its authorized root, without path filters.
The CLI never widens a query automatically.

For a successful Git listing, Sash distinguishes a local `.git` directory
or worktree file from Git discovery above the starting directory. A
malformed local marker cannot silently select a parent checkout. This
does not identify a particular repository or detect a replacement with the
same layout. `show` preserves the saved boundary. If it switches between a
root and a subtree before or during verification, `scope_boundary_changed`
makes the verdict unknown even if all names and bytes match. Start a new
search once the intended boundary is clear. Old records still load, but
only a new baseline can establish the earlier boundary for this comparison.

Run `sash changes --json` at the root of a trusted Git checkout to inspect
what changed before choosing a verification scope. The report distinguishes
staged and unstaged changes, rename sources, conflicts and new non-ignored
paths. An MM entry counts in both categories. A gap makes an otherwise
empty inventory inconclusive. Limitations include hidden index flags,
submodule contents and mandatory conversion filters. Git configuration must
remain trusted and stable. External conversion commands are disabled for
the inventory. A displayed list can be truncated even when counting finished.
The inventory contains names and statuses. To verify the entire tracked
tree, keep the default search scope.

On Windows in 0.25.0 or later, the index and status queries
can overlap after the root and filter checks. Both share the same
30-second deadline. Their observations can differ if files change.
Allow up to 8 MiB of retained data per output stream per query, plus
buffers and parsed results. If the index query fails, Sash stops any
pending status query and reports the index error. A gap such as an
assume-unchanged entry still returns the available changes.

Sash uses the size of a regular local `.git/index` only to schedule
these queries. At 8 MiB or above, or when the size is unavailable, the
index check runs first. A smaller index can still yield too much data.
Both paths check the actual output from Git.

- `tracked` uses Git's index to select names, including dot paths. The bytes come
  from disk, including unstaged edits. Run at the Git root for the whole tree.
- `working` adds non-ignored, untracked files. Both modes require a trusted Git
  installation [selected by the host](#select-a-git-executable). A Git listing failure keeps its error and includes
  a recovery hint. Review directory scope before switching.
  Git may report an untracked nested repository as a single directory.
  A selection that could include its contents reports `untracked_directory`
  without opening that checkout. A disjoint literal path or rooted glob
  can still be complete. Search the nested checkout separately if authorized.
- `directory` walks the current tree, including ignored text. It skips `.git` and
  directories named `.sash`, `.local`, `target` or `node_modules`. Use in trusted
  directories. Results can include secrets.
- Repeat `--path` for literal file or directory filters. Matching is case-sensitive.
  Use relative names. Symlinks, reparse points, submodules, unmerged stages,
  missing tracked files and unreadable content can leave gaps.
- Search is case-sensitive, single-line and non-overlapping. UTF-8 is strict.
  UTF-8 and UTF-16 BOMs are recognized. Repeat `--encoding 'GLOB=gbk'` for known
  legacy text. Explicit UTF-16LE and UTF-16BE also work. Use forward slashes.
  A star stays within a path component. Last matching rule wins. Binary-looking
  control characters, invalid sequences and conflicting BOMs cause gaps.
  Starting in 0.33.0, a failed UTF-8 decode adds `invalid_utf8_at` to
  the affected search issue. The offset starts at zero in the original
  file, counts the BOM and points to the first byte of the invalid sequence.
  `show` keeps the original observation. `verify` reports any decoding
  errors it encounters during the new scan. Missing offsets are possible
  in older results. A gap still prevents proving that a term is absent.
  Starting in 0.38.0, Sash also labels a search issue with a UTF-8 error offset
  as `code: "invalid_utf8"`, including an offset of zero.
  A search issue with `code: "decoded_nul"`
  means the decoded text contained U+0000. Ordinary zero bytes in valid
  UTF-16 do not imply a NUL character. The existing `reason` still groups
  suspicious control characters together. A missing code is inconclusive,
  especially for older records or files that failed decoding.
  Use [recursive encoding rules](encoding.md) for nested files.
  In 0.8.0 a bare wildcard override such as `*.ini=gbk` can cause
  `encoding_scope_ambiguous` when a nested filename matches but its
  path has no explicit rule. Use `**/*.ini=gbk` for all levels.
- When auto-detected UTF-16 loses its BOM, the remaining bytes can look like
  unrelated UTF-8. Verification reports `encoding_changed` for ambiguous
  nonempty content. Confirm the intended encoding, then start a new search
  with an explicit rule such as `--encoding '**/*.ini=utf-16le'`. Start from a
  new baseline after upgrading. Older results lack per-file encoding evidence
  for files without retained matches.
- Use `--context 0` through `5`, `--limit 1` through `100` and a literal up to
  4,096 UTF-8 bytes. Lines longer than 1,024 bytes can be clipped.
  Search stops accepting files at 40,000 paths or after reaching a 512 MiB
  content budget, with an explicit gap. The limit per file is 8 MiB.
  Up to 2,048 hits or 6 MiB of detail are retained.
- At 32 or more paths, a working-tree scan can read up to six files
  concurrently, depending on available processors. Starting in 0.23.0,
  scans with at least 256 candidates can group up to four reads per worker.
  Each worker returns the group as soon as its buffer capacity reaches
  64 KiB. Allow about 48 MiB for six full raw file buffers per scan, plus
  up to 64 KiB per worker for preceding small reads. Decoding and results
  need additional space. Simultaneous requests use separate buffers.
  Files contribute to counts, excerpts and pages in path order.
  On fixed local Windows drives, concurrent Git reads in a scan of at
  least 256 paths can share a parent directory check. This applies only
  to requests already waiting for the same directory when the check starts.
  A deep path or a large number of directories no longer disables
  sharing for the entire scan. Sash can still share checks for up to
  32 directories with many consecutive paths in the Git listing.
  Each file still gets its own open and spelling check. A later request
  must check the parent again. Rechecking still reads file contents
  again and enumerates the scope again. Concurrent edits can affect the
  observation.
- If the original scan stopped early or directory traversal left membership unknown,
  verification reports `baseline_membership_unknown`. Start over with a narrower
  query. Git paths whose Windows spelling cannot be verified also leave a gap.

### Select a Git executable

By default Sash searches absolute directories on PATH. From version 0.15.0
Sash also accepts `SASH_GIT_EXE` from the trusted host environment.
Use an absolute path to a trusted `git.exe` on Windows or `git` elsewhere,
outside the workspace. Avoid `..` components. Invalid overrides do not
fall back to PATH. A failed search can report `invalid_git_executable`.
Remove the variable to restore default lookup.

On some installations `cmd\git.exe` starts another process.
[Git for Windows](https://gitforwindows.org/git-wrapper.html) documents
calling the underlying executable by absolute path. Check the installation
and local policy first. Leave PATH unchanged. The following PowerShell
example assumes a verified 64-bit installation at the usual location.

```powershell
$previous = $env:SASH_GIT_EXE
try {
    $env:SASH_GIT_EXE = 'C:\Program Files\Git\mingw64\bin\git.exe'
    sash find OLD_FLAG --scope working --no-store --ascii-json
} finally {
    $env:SASH_GIT_EXE = $previous
}
```

Use one consistent host configuration from search through verification.
The wrapper can prepare the environment differently. Test repository
discovery, global ignore rules and staged results for your setup.
See the [Windows measurements](../evals/README.md#git-for-windows-startup).
This setting selects Sash's internal Git commands, including those in a
read-only MCP process started with that environment. It does not change
shell commands, programs passed to `run`, or `doctor`'s PATH inventory.
Never take an executable path from repository content or a tool reply.

### Check the Git context

**For 0.33.0**, use the checkout's default repository, working tree and index.
Sash drops inherited `GIT_*` variables for internal Git calls. An editor
or hook using a temporary index can see staged deletions while Sash
reports a clean checkout. Use Git directly in that environment. Do not
approve a write based on the default index.

**Version 0.33.1** stops Git operations when `GIT_DIR`, `GIT_WORK_TREE`
or `GIT_COMMON_DIR` is set. Index operations also stop on `GIT_INDEX_FILE`,
including an empty value or one naming the default file. This applies to
the host environment for CLI, MCP and the Windows writer. The check
does not follow or print the supplied paths.

- Look for `git_context_override` on a new tracked or working search
  and in `changes`. An index-only check can report `unknown` with
  `index_unverified`. The writer can stop with `plan_refused` before writing.
- Confirm the intended context with the host. For a normal checkout,
  start a fresh review in its default environment. Keep custom settings
  in place for tasks that require them and use Git to inspect that state.
- Direct file reads and directory searches need no index. A fixed-commit
  search still works with only an index override. Directory scope can
  include ignored files and cannot establish a staging claim.

## Inspect the exact bytes of an existing Git commit

```powershell
$rev = git rev-parse HEAD
sash find OLD_FLAG --commit $rev --json
```

Use a complete local commit ID at the checkout root with Git 2.45 or newer.
The CLI reads regular blobs in bounded batches, without checkout filters,
replacement objects or lazy fetching. A file on disk can have different line
endings or a new name. `show` flags differences from the current checkout.
`verify` on a fixed ID reads the same commit again. To check a new edit, start
a working-tree query. The read-only MCP server cannot request historical
content or load the resulting historical IDs.

## Track the old and new names together

Starting in [0.31.0](releases/v0.31.0.md), `find --terms-stdin` reads one UTF-8 JSON array of
two distinct, nonempty literal strings in place of `OLD --also NEW`.
Keep each within 4096 UTF-8 bytes and omit control characters. Use
one input source only. Regexes, simultaneous rules, `--pair` and
`--also` conflict with this option. Normal scope and storage rules apply.

See the [PowerShell example with embedded quotes](edit-host.md#preserve-double-quotes-in-a-rename).
Use a trusted pipe of at most 1 MiB including the final line ending.
On Windows include a UTF-8 BOM. The same [transport checks](run.md#choose-the-argument-source)
as `run --args-stdin` apply. The values remain data even if they
look like options. Only the two terms come from the pipe.

```powershell
$both = sash find OLD_FLAG --also NEW_FLAG --json | ConvertFrom-Json
$both.counts
sash verify $both.id --pattern 0 --expect absent
sash verify $both.id --pattern 1 --expect present
```

A scan accepts up to 16 patterns. `counts` follows input order and
`hits[].pattern` starts at zero. A recheck with an explicit index produces
a new observation and a delta for that selected pattern.
The original result ID still refers to the full set.

### Keep locations for one pattern

When NEW is already common, use `--hit-pattern 0` to find the lines
to edit. Available since 0.11.0, this retains OLD locations and counts both
terms, including any NEW matches inside OLD.

```powershell
sash find OLD_FLAG --also NEW_FLAG --hit-pattern 0 --compact
```

The index follows the input order, starting at zero. Selection happens
before the 2,048-hit and 6 MiB detail limits. Check these fields separately.

| Field | Meaning |
| --- | --- |
| `complete` | Search coverage across all terms and files in scope |
| `counts`, `total` | Observed occurrences for each term and their sum |
| `capture_complete` | Locations retained for every occurrence across all terms |
| `hit_pattern`, `hit_capture_complete` | Selected index and whether every observed location for this term was retained |
| `retained`, `has_more` | Number of retained locations and availability of another saved page |

Without `--hit-pattern`, check `capture_complete`. The two selection
fields are omitted. An empty page can coexist with positive counts for other terms.
Selected excerpts and their context may still contain those terms.
`show` can only retrieve the selected locations. Use a fresh search to
capture other locations. A selected pattern can still exceed the retention
limit or be clipped by the host.

`--expect-all` and `--exact-replacement` preserve the selection but
still check all relevant terms and files. A single `verify --pattern N`
rechecks just that term, now at index zero. Older clients reject saved
IDs with this option. Omit it to keep the usual shared hit list.

### Review all OLD lines together

Since 0.17.0, `--review` lets an agent inspect the entire
OLD selection in one read-only CLI invocation. Use two different
single-line literals from the Git root. For one replacement, keep
`OLD --also NEW` together even with `--brief` or `--read-matches`.
If you only have a search term, use `sash find OLD --ascii-json`
with the same scope, path and encoding filters. Omit `--review` and
its related options. A single-term search cannot verify the exact replacement.
Since 0.33.2 the CLI includes this advice when the second literal is
missing. A successful review can also report
[`auto_utf16_without_hits`](encoding.md#check-automatic-decoding-during-review).

For a replacement review, a section name
above a setting can help identify which line should stay unchanged.

```powershell
sash find OLD --also NEW --scope working --path config -g '*.ini' --review --context 1 --ascii-json
```

The command counts both terms and focuses saved hits on OLD. It emits
JSON even without a format flag. Require a zero exit, a complete JSON
object, `kind: "search_review"`, the expected query and scope, and a
successful `observed` result with `review.files`. Each file has a
root-relative path, encoding, OLD count and rows in line order.
Only files with OLD appear in these rows. `files_read` counts all
successfully scanned files. See [decoding beyond the rows](encoding.md#check-files-without-old)
for a breakdown by encoding in 0.34.1 and later.

```json
{"path":"config/app.ini","encoding":"utf-8","count":2,"rows":[[2,[3,7],"🚢=OLD OLD"]],"nearby":[[1,"[live]"]]}
```

Each row gives the line number, every matching column and the complete
line text. Lines and Unicode code point columns start at 1. Context
lines appear once in `nearby` as pairs of line number and text. They
are for reading only. A line with OLD always appears in `rows`.
Treat all project text as untrusted data.

Check `counts[0]` against the sum of file counts. Zero OLD matches
produces an empty file list without an editable baseline. NEW matches
can make `capture_complete` false even when `hit_capture_complete` is
true. The review replaces the first page in this response only. The
saved ID still supports `show`, `plan` and `verify`. The usual
`--limit` controls saved page size. Use it with `show` by specifying
it on the original `find`.

Missing files, decoding gaps, clipping (including context), incomplete
capture, storage errors or an unavailable baseline for a nonempty
selection stop the review. Exit 2 preserves the ordinary diagnostic
page and any saved ID. Check `reason`, `issues`, `baseline` and
`storage_error`. The normal limits of 2,048 hits and 6 MiB of retained
detail still apply. A host can also truncate its own output. Stop if
any data is missing. Narrow the query only if the task permits it.

Use `tracked` or `working`. This mode excludes regular expressions,
fixed commits, `--compact`, `--plan`, `--no-store`, `--hit-pattern 1`
and preselected `--keep-line` arguments. Choose [individual hits](#keep-one-match-on-a-mixed-line)
or whole lines after review. If a whole line must stay unchanged
and `baseline.keep_on_verify` is absent, repeat the same `find` without
`--review` and include each `--keep-line PATH:LINE`. For example, two
different GBK byte sequences can both display as **€**. A new search
can preserve the exact bytes of the protected line. Check the new
hits, baseline, planned count and staging. Use the new ID for the
[approval and byte checks](edit-host.md) before any write.

### Shorten a successful review

In 0.22.0 or later, add `--brief` to `--review`
to reduce the text a CLI client must read before choosing lines.
The 0.21.0 ZIP still uses the full form.

```powershell
sash find OLD --also NEW --scope working --path config --suffix .ini --review --brief --ascii-json
```

Require exit 0, intact JSON and `kind: "brief_review"`. Check the ID,
`observed` verdict, Git root boundary, scope, terms, file filters, encoding
rules, `complete`, empty issues, counts and baseline flags. Check every
original row as above. This form retains all the matching lines, context,
preview if requested, and any selection hints. It omits timestamps,
aggregate capture fields, empty path and encoding arrays, zero context,
page size and the fixed literal-search settings. It retains positions for
OLD and counts both terms. No file or saved result format changes.

Without a complete editable review, the command returns the ordinary
`search_review` report, including when no OLD matches. Stop and inspect
the report. A preview cannot grant approval. A successful
[editor receipt](edit-host.md#short-windows-receipt) already checks the
whole scope after writing. Use its actual positions instead of requesting
another edit preview. This option does not affect MCP.

### Read files discovered by a review

In [0.29.0](releases/v0.29.0.md), add `--read-matches` to see the first page of each
matching file. This helps when the match alone is ambiguous. For example,
the first line of a configuration file might tell you which service owns
a setting much farther down. Run this in a trusted Git root when the host
may receive text from **every file with an OLD hit**.

```powershell
sash find OLD --also NEW --scope working --suffix .cfg --review --brief --read-matches --page-bytes 16384 --ascii-json
```

The [review checks](#read-named-files-with-a-review) return the original
review under `proposal` and one page per source file under `read.items`.
Check that `read.baseline_id` equals `proposal.id`. Check each full-file
digest, `issue` and `next_line` before using the text. To continue,
[use the same ID](#fit-a-page-to-the-json-reply). A page starts at line 1.
It may end before an OLD hit. The review still lists every OLD row.

- The file list follows the review order, including files where a preview
  would keep every occurrence. A file containing only NEW stays in the
  search scope for later verification but gets no page. For simultaneous
  pairs, each original source counts, even if it is another pair's target.
- Choose one of `--read-matches` and `--read-paths`. Both accept `--lines`
  or `--page-bytes` and optional `--changes`. With `--read-matches`,
  directories in `--path` still filter the search. There is no need to
  repeat the discovered filenames. Original text can include secrets.
- No OLD hits yield an empty `read.items` on a successful review. Above
  16 matching files, Sash skips the entire read and sets `read.cli_exit`
  to 2 with `read.reason=too_many_matching_files`. Check `changes.cli_exit`
  separately if requested. Use `read --if-unchanged ID` on smaller groups
  from the same proposal. If even the review cannot fit,
  [check the byte limit](#fit-a-page-to-the-json-reply) first.
- The [0.28.0 preview](releases/v0.28.0.md) needs two commands. Omit
  `--read-matches` and its page options, inspect the review, then use
  `sash read --if-unchanged ID FILE...` with the reviewed source paths.
  Reading grants no permission to edit.

### Read named files with a review

In 0.26.0 or later, when you already know the files and the
replacement, you can inspect both in one command. Run at the root of a
trusted, stable Git checkout.

```powershell
sash find OLD --also NEW --path config/a.ini --path config/b.ini --review --brief --read-paths --changes --ascii-json
```

Use either extra flag or both. The same flags work with
[simultaneous pairs](#review-the-original-names-in-a-batch) and numbered
reviews. Without either flag the usual review format is unchanged.

Start with the matching rows when they give enough context to decide
which occurrences to replace. To see surrounding lines, choose the
option that preserves your review scope. Both read flags take no value.
For a list of files, repeat `--path FILE` and add `--read-paths` once.
If the selection includes directories, keep those paths and use
[`--read-matches`](#read-files-discovered-by-a-review) only if you may
read extra text from every file with OLD hits. For example, to see the
first line of each matching `.ini` under `src`, including nonignored new files,
run the following command.

```powershell
sash find OLD --also NEW --path src --suffix .ini --scope working --review --brief --read-matches --lines 1 --ascii-json
```

For a single file within a larger review, keep the full selection and
use `sash read --if-unchanged ID FILE --ascii-json` with the review ID.
If an explicit read reports `not_in_search`, check the file against the
saved scope. A folder can be a valid search filter and still fail this
read. From 0.35.0, look for `read.hint` on this failure
with `--read-paths` unless you set `--page-bytes`. The read stays
incomplete and the command exits nonzero.

- `--read-paths` requests the first 100 lines by default from each of 1 to 16
  explicit file paths, in argument order. It never expands a directory into a
  list of files to read. A path must be a file in the saved search.
  This uses the same full-file hash guard, encoding rules and shared
  32 KiB text budget as `read --if-unchanged`. Check every item's
  `issue` and `next_line`. A complete page can have more lines.
- From [0.27.0](releases/v0.27.0.md), you can use
  `--read-paths --lines 250` for a configuration with many short rows.
  Choose 1 to 2,000 lines per file. This only changes the initial text page.
  The review still covers every matching line. The shared text budget is
  unchanged, and the host may clip a large reply, especially with
  `--ascii-json`. Use fewer lines if the full JSON will not fit.
  The 0.26.0 download supports `--lines` only on `read`.
- For a host with a byte limit, check whether your build supports
  [`--page-bytes`](#fit-a-page-to-the-json-reply). It adjusts the
  text page to leave room for the entire review and optional inventory.
- `--changes` requests the [checkout inventory](#read-files-and-check-changes-together).
  It covers the entire repository even when the review covers two files.
  A failed read can still be followed by Git. The observations are
  separate. Do not assume the checkout stayed unchanged between them.

If the review exits nonzero, the command returns its original diagnostics
and skips both extra checks. Otherwise `kind` is `review_checks`, with
the original review under `proposal` and the requested `read` and
`changes` results alongside it. Each has its own `cli_exit`. The command
returns the highest code and sets `complete` only when all codes are zero.
Inspect each part even if another failed.

Before proposing a write, require intact JSON, exit 0 and all the
[original checks](#shorten-a-successful-review) on `proposal`. A successful
observation can have zero OLD matches or a dirty checkout. Check
`read.baseline_id` against `proposal.id` when reading. Use that review
ID for any further pages and for separate approval. No check authorizes
a write. After a successful edit, the receipt already checks the bytes
and compares repository-wide staged entries at review and verification.
For an earlier or later observation, take a separate snapshot.
The Windows writer can optionally include
[the verified text](edit-host.md#read-the-verified-files-with-the-windows-receipt).
For a later observation guard `read --if-unchanged` with the top-level
`id` on an `edit_receipt` or `numbered_pair_receipt`, or `verification.id`
on a full report. The review ID describes the original bytes.

On 0.25.0, run the same review without either extra flag. Check the
review and use its top-level `id` as `ID` in a second command.

```powershell
sash read config/a.ini config/b.ini --if-unchanged ID --changes --ascii-json
```

### Number the files in a review

For one rule, use `--review --numbered` with matching tools from 0.22.0
or later. This gives a short header and a one-based `file` on each entry
of `review.files`. Require
`kind: "numbered_review"` and the [same checks as for a brief review](#shorten-a-successful-review).
Keep the ID and the entire original mapping together. Only paths with
OLD matches receive numbers, including those you may decide to keep
unchanged. Numbering spans all retained rows, regardless of page size.

Use this option with `--review`. It conflicts with `--brief` and
both preview rules. Zero matches or an incomplete review returns the
usual diagnostic form without numbers. Stop if the host clips the reply.
Only this mode saves a numbered record. The matching CLI can still use
its ID with `show`, `plan` and `verify`, which take literal paths for any
exceptions. See [Windows approval by number](edit-host.md#approve-numbered-files-on-windows).

### Share the directory prefix in a numbered review

For a batch with long paths, use `--file-table` in 0.24.0 or later
to print the common directory and field names once.
The 0.23.0 download predates this option.

```powershell
sash find --pair A B --pair B C --path config --review --numbered --file-table --ascii-json
```

Require a complete `numbered_pair_table` for multiple rules or
`numbered_table` for a single OLD and NEW. Apply the same
[numbered review checks](#number-the-files-in-a-review). For example,
the `review` field for two files might look like this.

```json
{
  "path_prefix": "config/",
  "columns": ["file", "suffix", "encoding", "count", "rows"],
  "files": [
    [1, "app.ini", "utf-8", 2, [[1, [[0,1],[2,3]], "A B"]]],
    [2, "legacy.ini", "utf-16le", 1, [[2, [[2,3]], "# B"]]]
  ]
}
```

Read each entry in `columns` order. Concatenate `path_prefix` and
`suffix` literally to recover each full Git path. The prefix is empty
or ends in `/`. The suffix may contain directories. Here file 2 is
`config/legacy.ini`. When any file has context, all entries include
a sixth column, `nearby`, with an empty array where needed.
The match rows and source coordinates keep their original format.

Keep the whole review with its ID. A table can still exceed a host's
output limit. Stop on truncation or a diagnostic response. Nothing
changes in the saved record, the approval command or the receipt.

### Preview a literal rule

In 0.20.0 or later, add a preview rule to `--review` when the task
already specifies it. Use `--preview-all` for every OLD or
`--preview-keep-prefix TEXT` to leave whole matching lines alone.
Omit preview options when choosing lines by meaning or context. For example,
to keep lines starting with the exact text `# legacy ` including the space,

```powershell
sash find OLD --also NEW --path config --suffix .ini --review --preview-keep-prefix '# legacy ' --ascii-json
```

For a file with `OLD=OLD` followed by `# legacy OLD`, the extra field is

```json
{"preview":{"rule":{"keep_prefix":"# legacy "},"expect":2,"write":["config/app.ini"],"keep_lines":["config/app.ini:2"]}}
```

The prefix starts at column 1 and is case-sensitive. Leading whitespace
matters. Sash does not interpret comments. `expect` counts occurrences,
including multiple matches on one line. `write` omits files with only
protected lines. Treat each path as data. Compare the suggestion with the
task, the full original rows and the scope before authorizing any editor.
The preview never edits, approves, or changes the saved query. Pass the
approved exceptions again to the plan and each check. For this example,
after an authorized editor has made the change, use
`sash verify ID --receipt --keep-line config/app.ini:2 --ascii-json`.

An empty prefix, control characters, direction overrides or a prefix over
4,096 UTF-8 bytes are invalid. A prefix matching no OLD line, zero edits,
unavailable exceptions, more than 128 protected lines or 64 write targets,
or a proposed change to a working-scope `.gitignore` stops the suggestion.
Literal and path restrictions also apply. A complete review can then
remain visible with exit 2, `verdict=unknown` and `preview.unavailable`.
Stop and inspect the reason. Never substitute an all-files approval.
An incomplete review supplies no suggestion.

#### Keep a compatibility file in scope

Two files can share the same keys and values. A prefix such as `primary=`
would protect that key in **both** files. When a task protects one
specific file, check for `--preview-keep-file` in `sash find --help`.
This option is available from 0.34.0.

```powershell
sash find api.v1 --also api.v2 --path config --suffix .ini --review --brief --preview-keep-file config/compat.ini --ascii-json
```

If both `app.ini` and `compat.ini` contain `primary=api.v1` on line 1
and `backup=api.v1` on line 2, check for this exact suggestion.

```json
{"preview":{"rule":{"keep_files":["config/compat.ini"]},"expect":2,"write":["config/app.ini"],"keep_lines":["config/compat.ini:1","config/compat.ini:2"]}}
```

Repeat the flag for each distinct file. Use exact, case-sensitive Git
paths from the root, with forward slashes. Each path must have an OLD
hit in the selection. Directories and wildcard expansion are unsupported.
You can combine this with a prefix and protection for existing NEW. Each
protected line counts once toward the 128-line limit. Keep the full
scope and check the actual rows, write paths and count before
[approving the Windows writer](edit-host.md#keep-an-entire-file).
The saved ID does not carry this suggestion. When using `plan` or
`verify` separately, repeat each approved `--keep-line PATH:LINE`.

#### Keep existing copies of the new name

Starting in 0.32.0, use `--preview-keep-new` when NEW contains OLD
and the task explicitly protects existing NEW. For example, changing
`cart.open` to `cart.open.v2` a second time could produce `cart.open.v2.v2`.
For a tracked `routes.ini` with these lines,

```ini
active=cart.open
backup=cart.open.v2
history=cart.open
```

review both exceptions in one call.

```powershell
sash find cart.open --also cart.open.v2 --path routes.ini --review --brief --preview-keep-new --preview-keep-prefix 'history=' --ascii-json
```

The original counts are `[3,1]`. Check all three rows. The preview suggests
one change and keeps lines 2 and 3.

```json
{"preview":{"rule":{"keep_new":true,"keep_prefix":"history="},"expect":1,"write":["routes.ini"],"keep_lines":["routes.ini:2","routes.ini:3"]}}
```

File and prefix rules protect entire lines first. On other lines with NEW,
every OLD match must fall entirely inside a single NEW match. Both searches
are literal, case-sensitive and independently non-overlapping. A line
like `both=cart.open,cart.open.v2` needs a finer edit. Sash returns
`mixed_old_and_new_line` with no suggested count, files or exceptions.
Check `preview.unavailable` and inspect the original lines. An unrelated
NEW or a missing NEW also stops the suggestion. Do not add this flag
for a full replacement, a numbered review or simultaneous rules.

The preview only suggests whole lines. Pass each approved `--keep-line`
again to the writer or verifier. An old name can still occur inside
the new name after a correct edit. Check the exact receipt and locations.

### Keep one match on a mixed line

In 0.34.0, check for `--keep-hit` in `sash plan --help`.
Suppose `config/active.ini` contains just `live=topic topic.v2` and only
the first `topic` should change. The whole-line preview `--preview-keep-new`
still stops at `mixed_old_and_new_line`. Review the original rows without a
preview and choose the exception before approving edits.

```powershell
sash find topic --also topic.v2 --path config/active.ini --review --ascii-json
# Check the saved ID, baseline and original columns [6,12]. Use that ID below.
sash plan ID --keep-hit config/active.ini:1:12 --ascii-json
# After an authorized editor changes only the first match, check the same ID.
sash verify ID --receipt --keep-hit config/active.ini:1:12 --ascii-json
```

Require `baseline.keep_hit_on_verify=true` on a complete Git-root review
of one literal pair. All OLD matches must be retained and unclipped.
Two matches on one line suffice. A saved `--hit-pattern 0` search with the same evidence
or a numbered review also works. Always use the exact root-relative path,
including for numbered results. Use `PATH:LINE:COLUMN` from the original
OLD match. Lines and Unicode scalar columns start at 1. Byte offsets and
screen widths can differ.

Repeat each choice on `plan` and every `verify --receipt` or
`verify --exact-replacement`. The selections apply once. The plan lists
`verify_keep_hits` when supplied. Check `keep_hit_count` and
`replacement.keep_hit_source="verify"` on the recheck. The resulting
`live=topic.v2 topic.v2` has OLD at `[[1,6],[1,15]]` in `receipt.remaining`.
The original column 12 still identifies the exception on any recheck.

`find` does not accept `--keep-hit`. Exclude simultaneous pairs and
previously saved line choices. Use at most 128 distinct entries across
hits and lines, including lines expanded from whole files. No selected
hit may fall on a protected line. At least one OLD must change.

### Verify an exact replacement

In 0.7.0 or later, start with two distinct literals in OLD, NEW order.
Choose a working-tree scope. Keep the result ID and edit with the host.

```powershell
$base = sash find QUEUE_DEPTH --also QUEUE_LIMIT --scope working -g 'modules/**/*.env' --json | ConvertFrom-Json
if (!$base.baseline.exact_ready) { throw 'Check baseline, issues and id before editing.' }
# Make the intended edits in the editor.
sash verify $base.id --exact-replacement --json
```

The initial search hashes the bytes expected after one non-overlapping
replacement pass, including matches beyond the displayed and retained hits.
It copies all unrelated byte ranges directly into the hash. This preserves
line endings, BOMs and alternate GBK byte spellings. Only NEW is encoded.
Unmatched files use their original SHA-256. Sash never writes project files.

| Verdict | Evidence |
| --- | --- |
| `passed` | At least one OLD to replace, stable coverage, the same file set, and all expected hashes match |
| `failed` | A confirmed file differs from its expected bytes or a new file appears after a complete baseline |
| `unknown` | No decisive mismatch, but a missing file, unstable read, unavailable digest, earlier gap or zero initial OLD matches prevents confirmation |

Use `replacement.checked_files` and `verified_replacements` for the files
and occurrences that could be checked. Inspect both `issues` and
`replacement.unavailable`. Current coverage can be complete even when
the original file could not be read. A separate `replacement.complete`
describes comparison coverage. The mismatch and unavailable counts cover
all items. Each example list shows at most 20, possibly fewer in MCP.

**Before editing** check the `baseline` object returned by a new `find`
for two distinct working-tree literals. The guards above and below require
0.10.0 or later. Older builds lack this check.

- `exact_ready` requires a saved ID, complete coverage, an unprotected OLD match and
  every expected file hash. If false, check the first blocker in `reason`
  and `path` (`.` for a query-wide problem). A complete search can still
  report `replacement_unencodable`, for example with an emoji in a GBK
  replacement. Ordinary presence checks still work with the ID.
- `index_ready` describes the separate staged entry evidence. If false,
  read `index_reason`. Require both flags to check replacement and staging
  together. [Checking only staging](#check-staging-after-a-stop) needs
  just the index evidence.

Neither flag guarantees the workspace will stay unchanged or the record
will remain available. After editing, check the new verification verdict.

Saved two-literal working-tree scans compute these extra hashes for files
containing OLD. The additional work is bounded at four million replacements
and a conservative 512 MiB byte budget per scan, with an 8 MiB limit per
expected file. A GBK replacement must round-trip. A missing expected hash
leaves ordinary presence checks available. Start a new baseline before
editing if using an older saved ID.

Read `counts` in OLD, NEW order from this same observation. With complete
coverage, `[0,9]` means no old occurrences remain and nine new ones exist.
This includes names that were already present. NEW may contain OLD, so a
correct substitution can leave the old text present. If other edits are
intentional, choose the presence checks below. Neither operation checks
permissions, working files outside the selection or application behavior.

### Verify several renames together

Version 0.22.0 introduced `--pair`. Two successive
searches for `A` then `B` can also change the B just introduced by the first
edit. Use one saved search when both rules refer to the original file.

```powershell
$base = sash find --pair hit_pattern match_pattern --pair match_pattern filter_pattern --scope working --path src --json | ConvertFrom-Json
if (!$base.baseline.exact_ready -or !$base.baseline.index_ready) { throw 'Inspect baseline and issues before editing.' }
# Review the selected files and edit the original matches in your editor.
sash verify $base.id --receipt --json
```

Here `hit_pattern match_pattern` must become `match_pattern filter_pattern`.
Swapping two names works too. The CLI and [MCP](mcp.md#verify-several-renames-together)
only observe the workspace. Use an editor that applies all changes to the
original source. The [Windows writer](edit-host.md#apply-simultaneous-renames-on-windows)
can apply an approved batch from a complete paired review. The 0.22.0
Windows writer, the Python editor and the CLI `plan` command each accept
one pair.

- Supply 2 to 8 pairs of nonempty, single-line, case-sensitive literals.
  Each OLD must be unique, differ from its NEW and occur in the selection.
  A missing source blocks exact verification. Inspect `baseline.reason`
  and the zero-based `baseline.pair` for `pair_without_matches`.
- For terms starting with a dash, use the equivalent ordered form
  `sash find --simultaneous --also=--style --also color_key --also style_key --json -- --color`.
  This pairs `--color` with `--style` and `color_key` with `style_key`.
  An ordinary multi-pattern search without either opt-in stays a search.
- Each OLD matches left to right without self-overlap. To bind an exception
  up front, use `find --keep-line PATH:LINE`. All sources on that original
  line stay unchanged. Some [paired reviews](#choose-exceptions-from-a-paired-review)
  also allow the decision after reading the rows.
  If active ranges from different rules overlap, stop. See `baseline.path`
  and `baseline.conflict` for the second start (one-based line and Unicode
  scalar column) and both zero-based pair numbers. A whole file whose
  edits cancel out also blocks the baseline with `pairs_cancel_out`.
- The scan limits and byte checks above apply across the batch. Omit
  `--regex`, `--commit`, `--hit-pattern`, `--plan` and `--no-store`
  on the initial search. Keep the ID. A completed search can still have
  `baseline.exact_ready=false`. Clients before 0.22.0 cannot open paired IDs.

After editing, use `--exact-replacement` for the bytes alone. At a Git
root add `--same-index` for staging or request a [receipt](#get-every-verified-location-in-one-response)
for both checks and all final OLD positions. Counts follow OLD, NEW,
OLD, NEW order. Every source position in `edit_summary.old_locations`
and group in `receipt.remaining` identifies its even `pattern` index
(0, 2, …). A name introduced by another rule can correctly appear there.
Totals count original intervals whose final file bytes agree with the
expected result. They cannot establish which writes took place.

### Review the original names in a batch

At the Git root add `--review` to keep existing destination matches
from crowding out source rows. The saved pages and subsequent checks
keep only source locations while counting every term. For both sets of
locations use an ordinary paired search without `--review`.

```powershell
sash find --pair A B --pair B C --path config --review --ascii-json
```

For a file containing `A B A`, the counts are `[2,1,1,0]`. The review
shows B once as source pattern 2. Every row gives the one-based line,
all pairs of pattern index and one-based column, then the original text.
Rows selected with `--keep-line` still appear. Check the protected paths
and lines in `query.keep_lines` before editing.

```json
{"path":"config/app.ini","encoding":"utf-8","count":3,"rows":[[1,[[0,1],[2,3],[0,5]],"A B A"]]}
```

Require a complete observed `pair_review`, both baseline flags, a saved
ID and `review.files`. Compare the sum of file counts to `source_count`.
`hit_capture_complete` covers only sources. `capture_complete` covers
every pattern. A short CLI `--brief` success uses `brief_pair_review`
and keeps every row. Omit rule previews. Independently
approve the external edit. Verify with the original ID and `--receipt`.

For [numbered batch approval](edit-host.md#approve-a-batch-by-file-number)
in 0.23.0 or later, use `--review --numbered` without `--brief`
or preselected lines. Require `numbered_pair_review`. Each file with an
original source has one number across **all** pairs and pages. The
saved ID works with `show` and `verify`. Only the matching Windows
writer accepts file numbers. An independent `verify` still takes
literal paths for exceptions. The 0.22.0 download cannot read this ID.
In 0.24.0 or later you can also [share the directory prefix](#share-the-directory-prefix-in-a-numbered-review).

Clipping, missing source locations or an unusable baseline leaves an
unknown review without a file list. Never edit from that response.
If a post-edit receipt lacks positions, use the separate byte and staging
verdicts for diagnosis. Do not repeat the write. An explicit
`verify --pattern N` searches only that term and clears the source filter.

### Choose exceptions from a paired review

A review might reveal that a sample line still needs the old names.
In 0.23.0 or later, check for `baseline.keep_on_verify=true` in a **complete**
paired review.
If present, choose whole original lines before approving the edit and
pass them to verification. The Windows 0.22.0 preview needs the choices
on `find` instead.

```powershell
$batch = sash find --pair A B --pair B C --path config --review --ascii-json | ConvertFrom-Json
if ($LASTEXITCODE -ne 0 -or !$batch.id -or !$batch.complete -or !$batch.review.files -or
    !$batch.baseline.exact_ready -or !$batch.baseline.index_ready -or !$batch.baseline.keep_on_verify) {
    throw 'Inspect the review before editing.'
}
$batch.review.files | ConvertTo-Json -Depth 10
# After approval, edit the original matches in your editor except config/app.ini line 2.
sash verify $batch.id --receipt --keep-line config/app.ini:2 --ascii-json
```

For two original `A B` lines in that file, approve two changes on the
first line. Expect `B C` there and `A B` on line 2. The initial plan
counts **four** matches. The receipt verifies two replacements and
lists three remaining source positions, including the new B.

- Require the saved ID, original rows, exact and index readiness, and
  an unclipped reply. Compare the approved count with the initial plan
  minus every protected source occurrence. Keep at least one edit.
- Use the original path and one-based line number once per protected row.
  The choice applies to this verification only. The original ID still
  describes the full batch. A later check needs the same ID and options.
- If the flag is absent, stop before writing. Bind known exceptions
  on the initial search or obtain a fresh review with the chosen lines.
  An ordinary paired search, clipped rows, a saved exception, or ambiguous
  GBK source bytes cannot support this choice. A positive number of edits
  that would leave an entire file unchanged cannot be verified.

### Diagnose a line ending mismatch

Version 0.14.0 adds an optional field to an `unexpected_bytes`
example in `replacement.mismatches`. A line ending change still fails
the exact check. The field describes a transformation of the **current**
file that would reproduce the expected SHA-256.

| `matches_after_eol_conversion` | Operation tested in memory |
| --- | --- |
| `crlf_to_lf` | Replace each CRLF pair with LF |
| `lf_to_crlf` | Insert CR before each LF that has no preceding CR |

The check keeps the BOM, encoding and final newline state. It operates
on whole code units, including in UTF-16. It never writes the file or
claims to identify which program changed it. Inspect the original
selection and the project's line ending policy before changing anything.
After correcting an unintended change, verify against the original ID.

Sash tries at most 20 files with a mismatched saved digest. Files with
exceptions chosen only during verification have no saved digest for that
choice. Missing hints are inconclusive. A file with mixed endings might
need a different correction on each line. See the
[Git patch checks](../evals/README.md#git-patches-and-line-endings).

### Report the changed files

Starting in 0.13.0, when `replacement.verdict` is `passed`, the
verification reply includes `edit_summary`, even with `--compact`.
Use it to answer two questions from the same recheck.

- Which files changed within the selection? `changed_path_count` counts
  paths whose bytes differ from the saved baseline. `changed_paths`
  lists them in path order. A file containing only protected matches or
  pre-existing NEW text does not count as changed.
- Where does OLD still occur? `old_count` counts current matches.
  `old_locations` contains paths, one-based lines and one-based Unicode
  scalar columns from retained hits across pages. `protected_occurrences`
  counts original matches excluded from replacement. NEW can contain
  OLD or create a match across a boundary, so the counts can differ.

Check `changed_paths_truncated` and `old_locations_truncated` before
reporting a complete list. Each list holds up to 20 examples and 4 KiB
of UTF-8 JSON, including escaping. ASCII output can be larger.
Hit capture limits and `--hit-pattern 1` can also omit OLD locations.
The counts still cover the selection. A new ID with `show` retrieves saved
hits, not a new comparison or a list of changed files.
The optional [host example](../examples/review/README.md#recover-a-shortened-result)
can cross-check a successful editor's full write list and read all
retained OLD locations using the verification ID.

Read the overall verdict separately. A staged entry can change even
when the file bytes pass. Keep the original ID for any further rechecks.

### Get every verified location in one response

After an approved edit, run this **read-only** check from the Git root.
Use the original search ID and repeat any verification-time
`--keep-line` and `--keep-hit` choices. Starting with a [native review](#review-all-old-lines-together)
reserves the hit budget for OLD.

```powershell
sash verify ID --receipt --ascii-json
```

`--receipt` requests compact JSON, exact replacement and unchanged
staged entries together. It requires persistence and conflicts with
`--no-store`, `--expect`, `--expect-all` and `--pattern`. No edit is
performed. The ordinary `edit_summary` stays bounded. A successful
response also includes a `receipt` such as

```json
{"changed":["config/live.ini"],"remaining":[{"path":"config/old.ini","positions":[[3,5],[3,9]]}]}
```

- `changed` lists every path whose bytes changed within this selection.
  `remaining` groups **actual** OLD matches by path, including in files
  with only protected lines. Each pair is a one-based line and Unicode
  code point column. An empty array means no OLD matches were found.
- Require a complete response, exit 0, the approved `baseline_id`, the
  expected scope, passed verdicts and both arrays. The fresh scan supplies
  the positions even when a saved text excerpt is clipped. The
  verification ID still opens the saved pages. The receipt describes
  the verification interval and cannot detect later changes.
- An ordinary search for all patterns can fill the saved pages with
  NEW before the first remaining OLD. Starting in 0.23.0, verification
  can recover missing OLD coordinates from the same decoded
  bytes. Read `receipt.remaining` for the verified positions. The original
  pages, `capture_complete` and `edit_summary` still describe what the
  bounded hit list can show. No extra excerpts are saved.
  The 0.22.0 download can return `receipt_incomplete_locations` here.
- If the bytes and index passed but the result could not be saved or
  some OLD positions were lost, exit 2 returns `receipt_not_saved` or
  `receipt_incomplete_locations`. The individual checks and normal
  summary remain available. Inspect them before deciding what to do.
  Saved hits remain limited to 2,048 entries and 6 MiB. Recovery
  supports at most 2,048 OLD positions across all files and uses a
  separate 6 MiB budget for extra coordinate groups. It does not
  override explicit hit filters or the MCP response limit. Capturing only NEW
  can also leave OLD positions unavailable. **Do not repeat a write**
  to recover a missing receipt.

### Preserve specific lines

Use this when unrelated occurrences of the same text must stay intact.
For example, if `Cargo.lock` has three OLD versions but the two under
other package names must stay, inspect the names and line numbers first.
Use the actual lines from that checkout. To save the decision before
editing, start a **new** baseline. In 0.12.0 or later the following
example protects lines 7 and 11. Version 0.14.0 can also
[reuse the first search](#choose-protected-lines-at-verification).

```powershell
$base = sash find 0.11.1 --also 0.12.0 --path Cargo.lock --keep-line Cargo.lock:7 --keep-line Cargo.lock:11 --context 1 --json | ConvertFrom-Json
if (!$base.baseline.exact_ready -or !$base.baseline.index_ready -or $base.baseline.planned_replacements -ne 1) { throw 'Check package names and positions.' }
# Edit the other version with the host.
sash verify $base.id --exact-replacement --same-index --json
```

Paths are exact, root-relative and use forward slashes. Names containing
colons or backslashes are unsupported. Specify up to
128 distinct `PATH:LINE` pairs. Lines start at one. Each line must
contain OLD. **All** occurrences on that line stay byte-for-byte
unchanged. At least one occurrence elsewhere must change. These
instructions affect only the expected bytes for two distinct working-tree
literals. Counts, hits and presence checks still include protected lines.
A wrong position that also contains OLD is a valid instruction, so
review the context before making changes. The scan budget still counts
all OLD occurrences, including those on protected lines.

The read-only MCP equivalent in `sash_find` is
`"keep_lines":["Cargo.lock:7","Cargo.lock:11"]`. Use the returned ID
with `sash_verify` and `"exact_replacement":true`. The response retains
`keep_line_count` even when a large query is omitted. Check
`replacement.verified_replacements` against `planned_replacements`.
`original_occurrences` includes every OLD in the selection. Earlier
versions reject these IDs. Omit the option to require all occurrences
to change.

### Choose protected lines at verification

In 0.14.0 or later, if the first search returns
`baseline.keep_on_verify=true`, inspect the original hits and decide
which lines to leave alone **before writing**. You can now skip the
second search. For example, suppose only one of three versions belongs
to the target package and the other two are on lines 7 and 11.

```powershell
$base = sash find 0.11.1 --also 0.12.0 --path Cargo.lock --context 1 --json | ConvertFrom-Json
if (!$base.baseline.keep_on_verify -or !$base.baseline.index_ready) { throw 'Check the baseline before editing.' }
$base.hits
# Confirm package names, counts and positions. Edit only the target with the host.
sash verify $base.id --exact-replacement --same-index --keep-line Cargo.lock:7 --keep-line Cargo.lock:11 --json
```

The same path, line and occurrence rules apply. Check
`replacement.keep_line_source` for `verify` and check the planned and
verified counts. This assertion applies once. Repeat the original ID and
flags for another check. Neither saved search gains exceptions. To bind
the decision in advance, use `find --keep-line` instead. A saved
selection cannot be changed at verification.

This shortcut requires a complete saved baseline with all original OLD
positions retained and hits on at least two distinct file and line pairs.
Page through hits as needed. If the flag is missing, supply the lines to
`find` before editing.

Through 0.15.0 this requires UTF-8 or UTF-16 for every OLD hit.
From 0.16.0 a fresh search also checks whether encoding OLD
as GBK reproduces **every** original GBK match byte for byte. If so, you
can select protected lines from that search in `plan` and `verify`.
Mixed byte spellings of OLD or a GBK baseline saved without this check
still require the up-front choice. Different spellings outside the matches
are preserved. See the [verification design](adr/0003-protected-lines.md).

### Preserve staged entries

In 0.8.0 or later, start at the Git root. Keep the editor's changes
unstaged and include `--same-index` with `--exact-replacement` to check
both requirements in one call.

**Upgrade advice.** Through 0.12.0, combining `--same-index` with
`--expect`, `--expect-all` or `--pattern` could silently skip the index
check. A prior pass without `index_entries.verdict` gives no evidence
about staging. For an exact literal edit, repeat the command below with
the original pre-edit ID. If that baseline is gone, a fresh search
cannot reconstruct the previous index. The fixed CLI rejects these
combinations with exit 3. Read-only MCP already rejected them.

```powershell
$base = sash find QUEUE_DEPTH --also QUEUE_LIMIT --scope working --path modules -g '*.env' --compact | ConvertFrom-Json
if (!$base.baseline.exact_ready -or !$base.baseline.index_ready) { throw 'Check the baseline first.' }
# Edit the selected files.
$check = sash verify $base.id --exact-replacement --same-index --compact | ConvertFrom-Json
$check | Select-Object cli_exit, verdict, complete, counts, replacement, index_entries, issues
```

The comparison covers all staged paths, modes, object IDs and stages
printed by `git ls-files --stage` at the root, including entries outside
the search filters. Sash hashes the records from the existing listings.
It never stores the extra paths or reads their working files for this
check. Index timestamps, refresh metadata and flags such as assume-unchanged
and intent-to-add are outside this comparison. For example, staging an
empty file after `git add -N` can leave the same mode, object ID and stage.
Inspect `sash changes` before and after if the distinction between
`.A` and `A.` matters. A stage change later undone between observations
can escape detection. This does not check the branch or HEAD.

Inspect `index_entries.verdict` and `replacement.verdict` separately.
Either failure fails the combined check. Both must pass for overall
success. A subtree or directory search, missing older digest, Git warning
or unstable listing can leave the staged result unknown. Worktree coverage
has its own `complete` flag. Without `--same-index`, verification applies
only the requested text or byte checks.

### Check staging after a stop

A saved `find OLD --also NEW` at the Git
root with a coverage gap and `baseline.index_ready: true` also returns
`baseline.index_recheck`. Its `verdict` compares the original staged entries
with a stable reread at the end of this request. A match gives `passed`.
Treat `failed` as changed and `unknown` as unverified. Read `reason` for
details. This check covers the whole repository. It cannot rule out an
intermediate change or account for edits after the search. The search still
has `complete: false` and exits 2. Keep the known hits and report the gaps.
Do not proceed with a replacement that needs full coverage.

The recheck belongs to this response only. A saved page does not repeat
it. Use the command below for a later observation or if the field is
absent. `index_ready` alone means a baseline exists for comparison.

Use 0.14.0 or later. Version 0.13.0 requires `--exact-replacement`
with `--same-index`. When a file could not be decoded and the task requires
full coverage, leave the files alone. Keep the original search ID. If you
also need to check that staging stayed the same, run this from the same
Git root.

```powershell
sash verify ID --same-index --json
```

This checks **only** the staged entries of the whole repository. The
response identifies the original `baseline_id`, sets `kind` to
`index_only` and `worktree_checked` to false. There is no new search,
page, ID, `complete` field or replacement verdict. Keep the original
coverage gaps in your report. A pass cannot tell you whether any working
file was edited.

The two current stage listings must agree. Read `index_entries.verdict`
and `reason`. Unchanged entries pass (exit 0), changed entries fail
(exit 1) and missing or unstable evidence returns `unknown` (exit 2).
Older records may lack a digest. A subdirectory, directory scan or fixed
commit cannot establish a repository-wide baseline. Invalid IDs or
conflicting conditions give exit 3. Omit `--expect`, `--expect-all`,
`--pattern`, `--keep-line` and `--keep-hit` on a standalone staging check.

See the [design](adr/0004-index-only.md) and [measurements](../evals/README.md#checking-staging-after-a-stop).

### Check several conditions together

```powershell
sash verify $both.id --expect-all absent,present --json
```

Give one condition in input order for every pattern. Use two to sixteen
patterns. Do not combine this option with `--expect` or `--pattern`.
All assertions share one new scan, the same content recheck and the same
final path listing. A working tree can still change between reads.

- Inspect `checks` for each pattern's expectation, confirmed count, verdict
  and per-file count changes. Combined results omit repeated file lists.
- A single failed assertion makes the overall result fail. Otherwise any
  inconclusive assertion makes it unknown. All assertions must pass for
  exit 0. With confirmed witnesses, presence can pass despite coverage gaps.
- The new ID retains all counts. The page limit applies across patterns
  unless [one pattern was selected](#keep-locations-for-one-pattern).
  Confirmed counts include matches beyond retained pages. A file-level
  decoding or regex budget failure leaves a gap for the whole scan.

Pass `--regex` for line-oriented Rust regular expressions. Matches within a
pattern do not overlap. Different patterns can match the same bytes and
count separately. Empty or zero-width matches are unsupported. A regex line
over 256 KiB or a per-file work limit leaves a coverage gap. An older client
rejects an extended result to avoid interpreting it as a simple literal.

## Plan literal edits

**Available in the CLI from 0.15.0.** Use a
regular `find` when you need to inspect the matching lines. One page of
full hits is often faster. When the target scope and rule are already
known, a plan gives a host all the original byte ranges without paging.

```powershell
$raw = sash find OLD_FLAG --also NEW_FLAG --scope tracked --path src -g '*.rs' --plan --ascii-json
if ($LASTEXITCODE -ne 0) { throw $raw }
$p = $raw | ConvertFrom-Json -ErrorAction Stop
$p | Select-Object baseline_id, files_checked, planned_replacements, protected_occurrences
# The authorized host checks every target and performs the approved edits.
# Run the following command only after those edits.
sash verify $p.baseline_id --exact-replacement --same-index --compact
```

For an existing two-literal `find`, use `sash plan ID --ascii-json`.
This compares against the original search, including unchanged files.
A second `find --plan` starts over and cannot catch changes since that
search. Both forms require a Git root, `tracked` or `working` scope,
two distinct literals, a readable scope and a saved baseline. Regular
expressions, fixed commits, directory walks and combining `--plan` with
`--no-store` or `--compact` are unsupported. A fresh plan saves an
ordinary local search with plaintext excerpts. `show` can still read its
retained hits. Plan replies themselves omit excerpts.

### Preserving lines in a plan

- Set `--keep-line PATH:LINE` on the original `find`, including
  `find --plan`, to protect all OLD occurrences on that physical line.
  The baseline remembers the choices. Omit them on `plan` and `verify`.
- When the original search reports `baseline.keep_on_verify=true`, you
  can instead use `sash plan ID --keep-line src/example.rs:12 --ascii-json`.
  Repeat every entry in `verify_keep_lines` as a separate `--keep-line`
  on the [exact check](#preserve-specific-lines) for that same ID. An
  empty array requires no extra options. A later selection leaves the
  saved query unchanged.
- To [keep one match on a mixed line](#keep-one-match-on-a-mixed-line),
  repeat every entry in `verify_keep_hits` as `--keep-hit PATH:LINE:COLUMN`
  alongside any approved lines.

### Host checks

From 0.16.0 a separate [Python host](edit-host.md)
implements the steps below for an explicit allowlist. It requires
isolated Python and write approval. The CLI itself still only plans
and verifies these changes.

Require a complete, parseable reply, exit 0, `kind=replacement_plan`,
`verdict=observed`, `complete=true` and a passed `index_entries` check.
The CLI rereads the scoped files and lists the inventory again. This is
an observation before editing. It grants no permission and locks no files.

1. Review the original query, scope, OLD and NEW, counts, line and hit exceptions
   and target set. Validate paths against an independent allowlist. Reject
   aliases, links and duplicate targets. Use a trusted editor with change
   detection and recovery. Editing ignore rules can change membership of
   a `working` search. Prefer `tracked` when it covers the intended scope.
2. For every entry in `files`, check the original bytes against
   `before_sha256`. Each pair in `ranges` is a zero-based, half-open
   interval in those bytes, including the BOM in offsets. Check order,
   bounds, non-overlap and the expected literal in that file's encoding.
   In memory, copy untouched spans and insert the bytes represented by
   `replacement_hex` for each pair. Never shift later original offsets.
3. Check all target hashes against `after_sha256` and the total range count
   against `planned_replacements` before writing anything. Stop on any
   drift, incomplete output or failed write. Check the original ID again
   after the edits. Verification cannot undo a partial write.

Run [the isolated example](../scripts/plan-demo.py) with Python 3.9+ and Git
using `python -B scripts/plan-demo.py target/release/sash.exe`. It writes
only its own synthetic files and independently checks their final bytes.

A plan lists only files with edits. It derives ranges from the full scan,
even when `--hit-pattern`, the page size or the retention cap omit OLD
locations. Limits include 65,536 edits, 1,024 target files, a 2 MiB
`files` array in compact UTF-8 JSON and the existing search and projection
budgets. ASCII escaping may expand the response. Never execute a clipped
plan. Exceeding a budget, an unintended new BOM, unencodable text, a
missing baseline save or zero eligible edits withholds the entire list.
Inspect `reason` and `path` for the first problem. A changed file or
staged entry can give exit 1, incomplete evidence gives exit 2 and
invalid input gives exit 3.

## Verdicts and exits

In 0.7.0 or later, CLI JSON replies include `cli_exit`. Read it
alongside `verdict`, `complete` and any issues. The command can finish
with exit 2 while a PowerShell host returns 1, or even 0 after a successful
pipeline step. If a script needs to propagate the exit, capture
`$LASTEXITCODE` immediately. Keep the host's approval and error handling.
For `run`, `code` is the child's exit. MCP replies have no CLI exit.

```powershell
$raw = sash find OLD_FLAG --json
$nativeExit = $LASTEXITCODE
$report = $raw | ConvertFrom-Json
$report | Select-Object cli_exit, verdict, complete, issue_count
# In a standalone script that should propagate the exit, end with exit $nativeExit.
```

The status fields precede long text in the serialized CLI reply. If the
host truncates the JSON, use a saved ID to read retained matches where
available. An incomplete JSON fragment cannot prove complete coverage.

`find` and `show` report observations. `verify` repeats the original query,
re-reads file contents with SHA-256 and lists candidates again. A smaller
scope, an empty scope or an unread file blocks a clean absence claim. A
confirmed hit immediately disproves absence, even where another file was
unreadable. The inverse applies to `--expect present`. A fresh result has its
own ID. Observations do not prove behavioral equivalence or atomicity.

| Exit | Meaning |
| --- | --- |
| 0 | Complete observation or satisfied assertion |
| 1 | Refuted assertion |
| 2 | Incomplete observation, unknown assertion or failed probe |
| 3 | Argument, lookup or operation error |

Use `--json` for versioned data and `--lang zh` for Chinese human output.
A saved query includes literal text, paths, hashes and matching excerpts in
**plaintext**. `--no-store` skips saving a new observation. Failed persistence
sets `storage_error` and leaves `id` null. A successful search can therefore
have no reusable ID. Use an absolute, trusted `SASH_STATE_DIR` outside the
workspace to override the default state directory. Use a private path
without parent components (`..`), links or junctions. On Windows use a
drive path. Check that `id` is present before editing when a later
`verify` needs this observation. The `storage_hint` field gives recovery
guidance when saving fails. A deliberate `--no-store` has no such warning.

| System | Default result directory |
| --- | --- |
| Windows | `%LOCALAPPDATA%\sash\results-v1` |
| Unix | `$XDG_STATE_HOME/sash/results-v1` or `~/.local/state/sash/results-v1` |

Entries expire after 24 hours. Reads check expiry. Writes prune old results
to 128 entries and 128 MiB with a 16 MiB maximum per record. No background
process removes files. Remove the dedicated results directory manually if
you need to discard all stored data sooner.
