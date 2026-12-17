# Edit a reviewed selection

[中文](#中文) · [Host script](../scripts/sash-edit.py) · [Design](adr/0007-edit-host.md)

Use this optional **writer** for a mechanical literal edit after you know
which files and lines should change. Keep your usual editor for code
that needs judgment, concurrent workspaces, secrets or larger batches.
Sash itself supplies a read-only plan and the final check. MCP has no
write tool.

On Windows the [0.37.0 ZIP](install.md) includes a separate
[`sash-edit.exe`](#short-windows-receipt) alongside the Python script.
You can run the native program without Python or Node.js. Choose one
editor before approval. Neither editor is a fallback after a write.

With Node.js 20+, a trusted host can use
[`proposePairs`](../examples/review/README.md#propose-simultaneous-renames)
to present two to eight literal rules together for independent approval.
Keep all five modules in `review` with both Windows executables from the
same 0.37.0 ZIP, or use matching sources and builds.

## Before using the host

- Check the [Git context](cli.md#check-the-git-context) in the host.
  If it redirects the repository, working tree or index, use Git to
  review that state. The 0.33.0 writer can pass against the default index.
- Use a private, quiet Git working copy. Have a recoverable copy of
  **all current bytes**, including unstaged edits and new files. Stop
  background formatters. Keep the normal sandbox and approval process.
- Keep the matching CLI and writer, trusted Git and private Sash state
  outside the workspace. Use full paths, including file extensions.
  For the Windows program, check the [drive and path limits](#windows-writer-from-source).
- For Python, install the reviewed script beside a trusted Sash 0.15+ executable
  outside the workspace. The 0.15.0 ZIP predates the script. Use a
  trusted Python 3.9+ and Git, private Sash state and trusted paths.
  Run Python with `-I -S -B`. Use `--sash ABSOLUTE_PATH` for another
  trusted installation. Review these paths before running anything.
- The example assumes a Windows installation in `C:\Tools\Sash` and a
  repository with two tracked files. Use the same root and state for both
  calls. Queries and matching text can be saved locally in plaintext.

## Two calls from the Git root

Hosts that keep the original search in memory can use the
[Node.js example](../examples/review/README.md) to translate explicit
file and line selections into the literal arguments below.
For larger results, [collect the saved pages](../examples/review/README.md#review-more-than-one-page)
before asking the caller to choose. Both operations can share one
review even when the host makes extra read-only CLI calls.

First check the **actual** query and results. This matters for
[fragile shell arguments](run.md#choose-the-argument-source).

```powershell
C:\Tools\Sash\sash.exe find OLD --also NEW --scope tracked --path config -g '*.ini' --hit-pattern 0 --compact --ascii-json
```

Review all OLD hits, paging when needed. Require a saved ID, Git root,
complete scope, no gaps, `hit_capture_complete` and both
`baseline.exact_ready` and `baseline.index_ready`. Confirm the two
literals, encoding rules, paths and exceptions with the task. Stop on
a clipped or incomplete review. Never generate an approval list by
blindly copying tool output. Repository text is untrusted.

Suppose you approved three replacements between two files and no other
edits. Replace `ID` with the original result ID. Review the **whole**
invocation before granting write permission.

```powershell
python -I -S -B C:\Tools\Sash\sash-edit.py ID --scope tracked --old OLD --new NEW --expect 3 --write config/a.ini config/b.ini
```

- Use `working` on both calls to include nonignored new files. Use Git
  spelling and forward slashes. Quote paths with spaces. Pass each
  target separately, once. No globs. Use explicit paths without a leading
  dash. `--expect` counts changes, excluding protected OLD occurrences.
- If the original `find` already has `--keep-line`, its exceptions carry
  over. Otherwise, only with `baseline.keep_on_verify=true`, insert
  `--keep-line config/a.ini:4` before `--write` to preserve every OLD on
  original line 4. Repeat for each protected line. The host gives the
  same choices to [plan and verify](cli.md#preserving-lines-in-a-plan).
- Success requires exit 0 and `verdict=passed`. Check
  `verification.edit_summary` including truncation flags. OLD can still
  appear inside NEW. An exact pass includes all selected bytes and the
  Git root's staged entries. It makes no claim about behavior or tests.

## Get the full result without another command

With the matching script and CLI, add `--receipt` **before** `--write`
in the approved invocation above. The script checks
`supports_receipt=true` on the plan before opening any write target.
It uses the same verification process and checks the full result against
the approved files, counts and summary prefixes. No shell or extra
page request is needed to finish the list.

On success, read [`verification.receipt`](cli.md#get-every-verified-location-in-one-response).
It lists all changed paths and the actual OLD positions after editing.
If the check cannot supply every location, the script stops with a
nonzero exit. The files may already have changed. Inspect `written`,
`verification` and `sash` before taking any action. A missing receipt
is never permission to repeat the edit. Older executables still work
with the original invocation without `--receipt`.

## Short receipt from source

The Python script in 0.21.0 can return just the verified result of an
approved edit. The 0.20.0 ZIP predates this option. Keep the matching
CLI and script in the external directory above. Follow the
[same prerequisites](#before-using-the-host).
The CLI and MCP remain read-only for this operation.

1. At the Git root, read the original OLD rows. Use `working` in both
   commands to include nonignored new files. Check the actual query,
   counts, coverage, `baseline.exact_ready` and `baseline.index_ready`.
   Stop on errors, gaps or clipped output.

   ```powershell
   C:\Tools\Sash\sash.exe find OLD --also NEW --scope tracked --path config --suffix .ini --review --ascii-json
   ```

2. Only after confirming the original ID, literal pair, scope, exact
   replacement count and **every target** with the approver, run the
   editor once. This example **writes three replacements** across two
   files. If `baseline.keep_on_verify` permits it, insert a separate
   `--keep-line PATH:LINE` before `--write` per protected line and
   exclude its hits from the count.

   ```powershell
   python -I -S -B C:\Tools\Sash\sash-edit.py ID --replace OLD NEW tracked 3 --write config/a.ini config/b.ini
   ```

3. Require exit 0, a complete JSON object with `kind=edit_receipt`,
   `verdict=passed`, the original `baseline_id` and a new verification
   `id`. Check `scope`, `checked_files`, `edits` and both final `counts`.
   The editor has already verified exact bytes and compared all staged
   entries with the original search (`index_entries=passed`). Report the
   paths in `changed` and every group in `remaining`. Each group has a
   `path` and one-based Unicode `positions` as `[line,column]` pairs.
   Read the actual positions even on success. NEW may itself contain OLD.

`--replace OLD NEW SCOPE COUNT` includes the receipt requirement. Do
not combine it with the separate approval flags or `--receipt`. Use
the separate flags for values such as `--old=-flag`. Clients that
consume `verification.receipt` should keep their original invocation.
Failures retain the [full diagnostics](#failures-and-limits) when
available. Inspect the files before any further action. Never retry
just to get a reply.

## Windows writer from source

Use the same review, backup, sandbox and approval steps above. Use the
two executables from [one verified ZIP](install.md), or build the CLI
and [optional editor](adr/0008-windows-writer.md) together from a
trusted Sash checkout outside the project you plan to edit.

```powershell
cargo build --locked --release --bin sash --example sash-edit
```

For a source build use absolute paths to `target\release\sash.exe` for the search and
`target\release\examples\sash-edit.exe` for the approved edit. Git and
the private state directory must be the same throughout. For the two
files above, after reviewing the actual paths, show the entire command
with the original ID to the approver. This example assumes both trusted
executables were installed in `C:\Tools\Sash`.

```powershell
C:\Tools\Sash\sash-edit.exe ID --scope tracked --old OLD --new NEW --expect 3 --receipt --write config/a.ini config/b.ini
```

This invocation **writes files**. It calls the library for a fresh plan
and a full verification in one process. Keep `--receipt` with these
separate flags. The Windows writer requires exact long path spelling,
a fixed local drive and file identity support.
The writer requests list access on the root and parent directories
while it opens and checks each target. It stops if access is denied.
Keep other writers and directory renames out of the checkout.
Supply at most 128 additional protected lines. Leading dashes, controls
and bidirectional formatting characters in the selection are rejected.
Use an external timeout. Require exit 0, no diagnostics, a complete
ASCII JSON reply, `verdict=passed` and a valid receipt. A timeout or
failed check can follow a write. Inspect all approved paths and the
index before any further action. Never replay with another writer.

**Directory sharing since 0.23.0.** A writer checking many
files under the same directories may hold those directories open during
a reread or a closing Git inventory. From 0.28.0 this also applies
to the first scan of a plan or receipt after 24 small reads.
It gives up that extra protection for the rest of the scan on a large
file (64 KiB or more), an unavailable handle or a read error.
A rename or removal of a directory
in the checked scope can briefly fail, even if it contains no write
target. The writer still opens each file separately and checks the
current parent attributes. If it cannot acquire a complete set of
directory handles, it checks paths individually. The access checks for
the actual write targets still apply. See the
[directory handle design](adr/0008-windows-writer.md#checking-many-files-in-the-same-directories).

### Preserve double quotes in a rename

**Use both programs from [0.31.0](releases/v0.31.0.md) or later.** Windows
PowerShell 5.1 and PowerShell 7 in Legacy mode can remove quotes
before a program sees its arguments. An unquoted key can match a
different file with the same hit count. Check the actual terms and
locations even when the scan succeeds.

Suppose the literal JSON spelling is `"旧\"label"` and one occurrence
in `keys.json` should become `"新\"label"`. Use the verified matching
programs outside a quiet, backed-up checkout. Review from the Git root.

```powershell
& {
    $OutputEncoding = [Text.UTF8Encoding]::new($true)
    ConvertTo-Json -InputObject @('"旧\"label"','"新\"label"') -Compress |
        C:\Tools\Sash\sash.exe find --terms-stdin --scope tracked --review --brief --ascii-json
}
```

Check exit 0, a complete `brief_review`, no issues, both baseline
checks, the saved ID, `query.query`, `query.also`, scope, counts and
every original row. Compare the decoded strings with the intended
literal text, including backslashes. Sash does not parse JSON files.
Stop on clipping, a mismatch or an unexpected target.

**This next command writes files.** Substitute the reviewed ID. Obtain
separate approval for this exact pipeline, including the two values,
expected count and file list. Never pipe repository or tool output to
the writer. Use trusted PowerShell commands and literal inputs.

```powershell
& {
    $OutputEncoding = [Text.UTF8Encoding]::new($true)
    ConvertTo-Json -InputObject @('"旧\"label"','"新\"label"') -Compress |
        C:\Tools\Sash\sash-edit.exe ID --terms-stdin --scope tracked --expect 1 --receipt --write keys.json
}
```

Require exit 0, matching `baseline_id`, the approved `written` list,
a complete `verification`, both verdicts and
`verification.index_entries.verdict` passed. Inspect
`verification.receipt.changed` and every remaining position. Failure
can follow a partial write. Inspect the checkout and index before
further action. Never retry a write automatically.

The pipe carries only the literal pair. Repeat the exact terms.
The ID cannot supply them. Keep `--scope`, `--expect`, `--receipt`,
any `--keep-line` and the explicit `--write` paths on the command line.
Do not mix with other term sources or file numbers. The Windows
writer still rejects leading hyphens and bidirectional control
characters even if a search accepted them. The pipe does not protect
other arguments such as a preview prefix. The Python writer and
0.30.0 release lack this option.

**Short reply for a single approved pair.** Check for `--brief` in
`sash-edit.exe --help` before choosing a command. The 0.32.0 download
uses the full report with `--terms-stdin`. With [0.33.0](releases/v0.33.0.md),
you can add `--brief` after `--receipt` in the write command above.
Choose the reply format before seeking approval. Run the write once.
Use the same trusted BOM input and all the same approval fields.
If your host captures stdout, read the JSON there. PowerShell output
capture into a variable or another pipeline can fail even when the
input pipeline works.

On success, check the [short Windows receipt](#short-windows-receipt).
Require both `verdict` and `index_entries` to be `passed`. Check
`baseline_id`, `scope`, `checked_files`, `edits`, `counts`, `changed`
and `remaining`. Use top-level `id` for the verified state, including
when checking `readback.id` with `--read-written`. If verification fails,
the normal failure report still applies. Never repeat an uncertain write.

`--brief` also works with explicit `--old` and `--new` and the same
`--scope`, `--expect`, `--receipt` and `--write` fields. Do not add it to
`--replace`, `--pair` or a numbered selection.

### Apply simultaneous renames on Windows

Use both Windows executables from the [0.37.0 ZIP](install.md) or
[build them together](#windows-writer-from-source). Check that
`sash-edit.exe --help` lists `--pair`. The 0.22.0 Windows writer and
Node.js session accept one pair per edit. The Python editor still
accepts one pair. Follow the [checkout and approval requirements](#before-using-the-host).

Suppose `config/app.ini` contains two lines, both reading `A B`. Change
the first to `B C` and keep the second intact. Applying the two rules in
sequence would produce `C C`. Start at the Git root and review all
sources before choosing exceptions.

```powershell
C:\Tools\Sash\sash.exe find --pair A B --pair B C --scope tracked --path config --review --brief --ascii-json
```

Require a successful, complete `brief_pair_review` or `pair_review`,
the original saved ID, the expected query and scope, both readiness
flags and every source row. Stop on any gap or clipped display.
Use a search without preselected exceptions. For any line to be kept,
require `baseline.keep_on_verify=true` and select the whole original
line. Here the review shows four source occurrences. Protecting the
second line leaves **two** approved changes, both in the same file.

**The next command writes in place.** Substitute the actual ID and
independently approve the complete invocation first.

```powershell
C:\Tools\Sash\sash-edit.exe ID --pair A B --pair B C --scope tracked --expect 2 --keep-line config/app.ini:2 --receipt --write config/app.ini
```

- Repeat all 2 to 8 pairs in their original order. Supply the scope,
  total edit count, each exception and exactly the changed paths.
  Use literal paths with this review. A file with every source
  protected gets no write. The short `--replace` form takes one rule.
- The writer rechecks the review, all selected bytes and staged entries.
  It prepares each file from its original byte ranges, checks the expected
  hash and predicts the final source locations before the first write.
  The review and predicted receipt must fit the capture limits of
  2,048 source hits and 6 MiB of hit details each.
- Check exit zero, no diagnostics, `verdict=passed`, `written` and
  `verification.receipt`. In this example `remaining` has pattern 0
  (A) at line 2 column 1 and pattern 2 (B) at line 1 column 1 and line 2
  column 3. The new B counts even though its source was A. The writer
  compares every predicted position with the verified bytes and checks
  staging. Follow the [failure procedure](#failures-and-limits) on any
  uncertainty. Never replay the batch to get another report.

#### Approve a batch by file number

Long paths repeated for both targets and exceptions can exceed the
Windows command line limit. With matching 0.23.0 or later tools, choose this form
**before** editing. Use it once, as an alternative to the commands above.

```powershell
C:\Tools\Sash\sash.exe find --pair A B --pair B C --scope tracked --path config --review --numbered --ascii-json
```

Apply the same review checks. Require `kind=numbered_pair_review` and
an explicit `file` on every entry. Check all original paths, lines,
source pattern numbers and columns. Only files containing sources
receive numbers. A fully protected file keeps its number. In this
example confirm that file 1 is `config/app.ini` before approving the
following command with the original ID.

```powershell
C:\Tools\Sash\sash-edit.exe ID --pair A B --pair B C --scope tracked --expect 2 --keep-row 1:2 --receipt --write-files 1
```

Use one-based `FILE:LINE` for each protected row and list just the
changed file numbers. Never mix these options with literal selections
or reuse numbers across reviews. The writer expands the saved mapping
and checks it against a fresh scan even if there are no exceptions.
By default the receipt includes full paths and source pattern numbers.
Capture all of it in the host.

For batches with long paths, 0.24.0 or later can return the
[numbered review as a file table](cli.md#share-the-directory-prefix-in-a-numbered-review).
Check `kind=numbered_pair_table` and restore every path before approval.
The same file numbers apply to the command and any numbered receipt.

#### Return file numbers in the receipt

For long paths, keep the complete `numbered_pair_review` or
`numbered_pair_table` and its file mapping. With the [0.37.0 ZIP](install.md),
check that **the writer's** help lists `--numbered`. The 0.23.0 download
supports numbered approval but still returns paths. Choose the response
format **before** approving a write. Never repeat an edit for a shorter reply.

For the same file 1 and protected line 2 above, use this command
**instead of** the path-reporting write. It changes the files.

```powershell
C:\Tools\Sash\sash-edit.exe ID --pair A B --pair B C --scope tracked --expect 2 --keep-row 1:2 --receipt --numbered --write-files 1
```

Require exit 0, no diagnostics and a complete `numbered_pair_receipt`
with `verdict=passed` and `index_entries=passed`. Check `baseline_id`
against the reviewed ID and keep the distinct verification `id`. Check
`scope`, `checked_files`, `edits` and the final `counts` in rule order.
In this example `changed` is `[1]`. Each group in `remaining` is
`[file, pattern, [[line, column], ...]]`.

```json
[[1,0,[[2,1]]],[1,2,[[1,1],[2,3]]]]
```

File, line and Unicode character column start at 1. Source patterns use
zero-based offsets into the ordered list of old and new terms, so A is
0 and B is 2. Use the original review mapping even when all lines in a
file are protected or the approval lists files in reverse order.
Checks still use full paths. Only successful reports use the shorter
format. On failure or a clipped reply, [inspect the checkout](#failures-and-limits).

### Short Windows receipt

Check the pair at [installation](install.md). If the [local preview](agents.md#private-windows-preview)
confirms the writer digest and the trusted installation is unchanged, skip
repeat version checks. Run `sash.exe guide --agent writer` for a two-call example.
The same approved edit above can use this **alternative** invocation.
Choose one spelling before writing and approve that entire command.

```powershell
C:\Tools\Sash\sash-edit.exe ID --replace OLD NEW tracked 3 --write config/a.ini config/b.ini
```

As with the [short Python receipt](#short-receipt-from-source), include
any `--keep-line PATH:LINE` before `--write`. The positive count excludes
all protected occurrences. Never combine `--replace` with `--receipt` or
the separate approval fields. The successful `edit_receipt` contains
every changed path and remaining position along with the checked count,
baseline and verification IDs, and staged-entry verdict. On failure the
writer keeps the detailed report when available. Inspect the checkout
even if no reply arrived.

For one rule, the [Node.js session](../examples/review/README.md#use-the-windows-writer)
accepts this executable as `nativeEditor` with `start` or `propose`.
By default only protected OLD positions may remain. For an explicit
[single pass](../examples/review/README.md#replace-each-original-match-once),
the host predicts all remaining positions and checks them against the receipt.

### Keep an entire file

In 0.34.0, check for `--keep-file` in
`sash-edit.exe --help`. Use it only with the matching Windows CLI and
named write paths. A protected file stays in the search, pre-write
checks and verified receipt. Its OLD positions remain visible.

For the [two identical configurations](cli.md#keep-a-compatibility-file-in-scope),
review all four hits. The preview is optional. If the rows are enough
to decide, omit `--preview-keep-file` from the review and keep
`--keep-file` in the approval. Require a complete review with no issues, a Git
root and all three baseline flags (`exact_ready`, `index_ready`,
`keep_on_verify`). Under the [usual precautions](#two-calls-from-the-git-root),
separately approve the full command with the review ID in place of `ID`.

```powershell
C:\Tools\Sash\sash-edit.exe ID --replace api.v1 api.v2 tracked 2 --keep-file config/compat.ini --write config/app.ini
```

Check the [short receipt](#short-windows-receipt). Expect only
`config/app.ini` in `changed` and the two original positions in
`config/compat.ini` in `remaining`. The protected file contributes no
`--read-written` text. If the result is missing or incomplete, inspect
the checkout and index. Never repeat the write automatically.

Repeat `--keep-file` for distinct exact paths with source hits. Each
path must be omitted from `--write` and from `--keep-line`. Use
`--keep-line` for partial exceptions in other files. The combined limit
is 128 protected source lines, counting multiple hits on a line once.
For simultaneous pairs the writer keeps every original source in each
named file. That mode still requires external selection. The numbered
workflow continues to use `--keep-row`.

### Keep one original match

In 0.34.0, check the plan and writer help for
`--keep-hit`. Suppose `config/active.ini` starts with `live=topic topic.v2`
and `config/legacy.ini` contains `replay=topic`. The task calls for
upgrading only the first value in the active file. Review the original
scope from the Git root under the [usual precautions](#two-calls-from-the-git-root).
Use a plain review. The whole-line `--preview-keep-new` rule still stops
on this mixed line.

```powershell
C:\Tools\Sash\sash.exe find topic --also topic.v2 --path config --scope tracked --review --brief --ascii-json
```

Require a complete successful review, no issues and `baseline.exact_ready`,
`index_ready`, `keep_on_verify` and `keep_hit_on_verify` all true here.
Check the two paths, the original text and all three matches. Only
`active.ini` should change. Protect its second match at original line 1,
column 12 and all of `legacy.ini`. Separately approve the full command
with that review ID.

```powershell
C:\Tools\Sash\sash-edit.exe ID --replace topic topic.v2 tracked 1 --keep-hit config/active.ini:1:12 --keep-file config/legacy.ini --write config/active.ini
```

Require the [short receipt](#short-windows-receipt) to pass for the same
ID, index and one edit. The result is `live=topic.v2 topic.v2`. Each new
value contains the search term, so check `remaining` at columns 6 and 15
in the active file and 8 in the legacy file. On failure inspect the files
and index before taking further action.

Use one `--keep-hit PATH:LINE:COLUMN` per original OLD match. Both numbers
start at 1. Count Unicode scalar values for columns, including tabs as one.
Always take these positions from the original rows. The writer accepts
this flag with a single literal pair and explicit write paths only.
For hit exceptions alone, `keep_hit_on_verify` suffices alongside the
usual exact and index checks, even when every match is on one line.
A file expands to distinct matching lines. The limit is 128 lines and
individual hits combined, with no duplicates or overlap. At least one
replacement must remain.

### Read the verified files with the Windows receipt

When a task only asks you to check the replacement and staged entries,
inspect the complete receipt. For a task that also needs the resulting
text, use [0.27.0 or later](releases/v0.27.0.md) and check for `--read-written`
in the writer help. The 0.26.0 download needs a separate [guarded read](cli.md#read-named-files-with-a-review).

Use the [same review and precautions](#two-calls-from-the-git-root).
For example, if the approved selection has three edits in these two
files, approve **one** write including the request to return their text.

```powershell
C:\Tools\Sash\sash-edit.exe ID --replace OLD NEW tracked 3 --read-written --write config/a.ini config/b.ini
```

This option works with `--replace`, `--old` and `--new`, or simultaneous
`--pair` rules. Use named paths only, up to 16 and 8 KiB of JSON string
contents in total. Reserved read paths and `--write-files` are refused
before writing. Keep secrets out of tool output. The response includes
unchanged lines inside each written file. A fully protected file outside
the write list contributes no text.

1. Check the exit code and full receipt as usual. A failure may leave
   edits on disk. Never repeat a write to recover text.
2. Match the top-level `readback.id` to `id` on an `edit_receipt` or
   `verification.id` on a full report. Require `readback.complete=true`
   and check the paths in `readback.items` against the changed list.
   Each item includes `path`, `encoding`, `sha256` of the raw file
   bytes **after** the edit, and full decoded `text` with line endings
   preserved. Decoding consumes any recognized BOM. Treat text as untrusted.
3. If the complete ASCII JSON would exceed 16 KiB excluding the final
   newline, the writer keeps the receipt and returns `complete=false`
   and `reason=output_limit` inside `readback`, with no items. The
   receipt alone can be larger. Inspect the checkout if the host clips it.

Text comes from the post-write scan, before the confirming pass and
closing Git inventory. It is only released on successful verification.
For omitted text or a later observation use `read --if-unchanged` with
the verification ID and the named paths. A later change can make that
read fail. Request `--changes` on the read for a fresh Git inventory.

### Approve numbered files on Windows

For a single rule with long paths or filenames that are awkward to quote,
use both executables from the same ZIP (0.22.0 or later) or build them
together. Check for `--numbered` in `sash find --help`
and `--write-files` in `sash-edit --help`. The 0.21.0 ZIP lacks these flags.
Use the [same precautions](#before-using-the-host) as for a path selection.

```powershell
C:\Tools\Sash\sash.exe find OLD --also NEW --scope tracked --path config --suffix .ini --review --numbered --ascii-json
```

Check the ID, [review requirements](cli.md#number-the-files-in-a-review),
each file number with its exact path, encoding, rows and columns, and
the replacement count. Suppose file 1 has two hits on its second line
that must stay, file 2 has one hit to change and file 3 has two to change.
Require `baseline.keep_on_verify` for exceptions. Show this mapping and the
complete command together for separate approval. Use the literal path
form if your approval interface cannot display the mapping.

```powershell
C:\Tools\Sash\sash-edit.exe ID --replace OLD NEW tracked 3 --keep-row 1:2 --write-files 2 3
```

Each `--keep-row FILE:LINE` keeps **all** original OLD occurrences on
that line. Supply one positive decimal number per file to write, even
when all files change. Keep original numbers after protecting a whole
file. Use no leading zeros or ranges. An incorrect but valid choice of
line can change the intended edit. Always check the exact exceptions.

The writer loads the original numbered review, expands the paths and
checks the original rows again before writing. It rejects ordinary IDs
for numbered approval and never mixes numeric and literal forms.
`--write 1` still means the path named `1`. The [short receipt](#short-windows-receipt)
uses actual paths and includes every remaining OLD position, even if a
replacement created it. The editor applies a single pass. The Node host's
additional policy for unexpected OLD positions only applies in that host.

## Failures and limits

On refusal, inspect `phase`, `reason`, `partial_path`, `written` and
any `sash` or `verification` details. Each file is rewritten **in place**.
`written` lists completed file syncs. A write or sync error can leave the
current file partially changed. Later verification may fail even after
every write. There is no rollback, multi-file transaction or automatic
retry. A missing, clipped or invalid reply gives no assurance that files
are unchanged. Wait for the writer to stop. Never repeat the write for
a missing reply.

For a single replacement rule with a complete review, recheck the quiet
Git root using the same private state and **original review ID**. Run
`sash verify ID --receipt --ascii-json`. If you chose protected lines
after review, repeat every approved `--keep-line PATH:LINE` on that
command. Keep any exceptions already saved in the review as they are.
Require exit zero, a passed verdict, passed `replacement` and
`index_entries` verdicts and the expected counts, `receipt.changed` and
`receipt.remaining`. This checks the current files and staged entries.
It cannot establish whether the host received the earlier reply. If
anything is uncertain, inspect all authorized paths and the index and
recover from your copy as needed.

**Which fields should a host read?** For one rule, the Windows
`edit_receipt` and a separate `sash verify ID --receipt` report use
different JSON paths. In either report, `baseline_id` must match the
original review ID. If the writer's reply is unavailable, compare the
read-only result directly with the approved changes.

| Evidence | Windows `edit_receipt` | Read-only `verify --receipt` |
| --- | --- | --- |
| File check | `verdict` | `verdict` and `replacement.verdict` |
| Staged entries | `index_entries` | `index_entries.verdict` |
| Files checked | `checked_files` | `replacement.checked_files` |
| Replacements | `edits` | `replacement.verified_replacements` |
| Modified paths | `changed` | `receipt.changed` |
| Remaining positions | `remaining` | `receipt.remaining` |

Each batch is limited to 64 files, 8 MiB per source or result, 64 MiB of
projected data, the [plan limits](cli.md#plan-literal-edits) and OS
argument limits. Use ordinary local files with stable identities. Links,
reparse points, special files, duplicate identities, ambiguous paths and
editing `.gitignore` under `working` are refused. The host checks path
components and file handles, but cannot prevent a concurrent swap.
Python's strict codecs can reject GBK byte spellings accepted by Sash.
Use a compatible editor in that case.

## 中文

**先确认宿主的 Git 环境。** 0.33.0 会忽略宿主指定的临时索引，即使核验通过，
也可能检查了另一份暂存区。若宿主设置了 `GIT_INDEX_FILE`、`GIT_DIR`、
`GIT_WORK_TREE` 或 `GIT_COMMON_DIR`，请保留所需设置，用 Git 核对实际状态，
不要据此批准写入。[0.34.0](cli.md#check-the-git-context)遇到这些设置会拒绝相关操作。
空文件从 `git add -N` 变成正式暂存时，索引条目的模式、对象和阶段可能都不变。
需要区分时，对照修改前后 `sash changes` 的 `.A` 和 `A.`。

**双引号必须原样保留时**，请使用 [0.31.0 或更新版](releases/v0.31.0.md#中文) 配套程序，确认两者都支持
[`--terms-stdin`](#preserve-double-quotes-in-a-rename)。0.30.0 下载版和 Python 写入器不支持。
上例在局部块内设置带 BOM 的 UTF-8 输出。审阅时核对实际收到的旧词、新词、文件、位置和基线，
仅核对次数可能错改同名文本。整条写入管道和两个字面量须单独获准。不要将项目或工具输出送入写入器。
范围、次数、保留行和具名文件仍在命令行单独给出。完整核对回执中的改动、残留和暂存结果。
其他参数仍需正确引用。失败先查文件和暂存，勿自动重写。

**只缩短成功回执。** 下载版 0.32.0 的 `--terms-stdin` 仍返回完整报告。使用 [0.33.0](releases/v0.33.0.md#中文) 时，若写入器的
`--help` 列出 `--brief`，可在批准前决定是否在上例的 `--receipt` 后加 `--brief`。
保留原有带 BOM 的输入管道和全部审批字段。让宿主直接接收 JSON，
避免在受限环境中对输出再做 PowerShell 变量赋值或管道处理。
成功后核对 `edit_receipt` 的 `baseline_id`、`scope`、`checked_files`、`edits`、
`counts`、`changed` 和 `remaining`，要求 `verdict` 和 `index_entries` 均为 `passed`。
核验结果编号在顶层 `id`。使用 `--read-written` 时核对 `readback.id`。失败报告不变。
该选项也支持显式 `--old` 和 `--new`，不能与 `--replace`、`--pair` 或编号模式混用。

**整份保留兼容文件。** 0.34.0 支持[按路径预览](cli.md#keep-a-compatibility-file-in-scope)。
确认配套程序的帮助分别列出 `--preview-keep-file` 和 `--keep-file`。配置目录仍按原范围审阅，
逐一核对完整命中、保留行、实际替换数和写入路径。若只看命中行即可判断，
可省略预览，写入审批仍须明确哪些文件整份保留。要求基线三项均已就绪。
单独批准[写入命令](#keep-an-entire-file)，每份保留文件在 `--write` 前指定一次
`--keep-file config/compat.ini`，用区分大小写的完整 Git 相对路径。该文件须有旧词命中，
不能同时列入写入或逐行例外。其他文件仍可用 `--keep-line`，总计最多保留 128 行。
被保留文件仍须通过核验，旧词位置应在 `remaining` 中，写后正文仅含实际改动文件。
编号审批继续使用 `--keep-row`。失败或回执不完整时先查现场和暂存，勿自动重写。

**保留同一行的部分命中。** 0.34.0 支持[按原始位置保留](#keep-one-original-match)。
例如把 `live=topic topic.v2` 中第一个值升级，第二个值保持原样。用普通 `--review` 核对整个范围，
整行预览遇到这类混合行仍会停下。除常规检查外，按命中保留要求 `baseline.keep_hit_on_verify=true`。
同时保留文件或整行还需要 `keep_on_verify=true`。按原文指定 `--keep-hit config/active.ini:1:12`，
行列从 1 开始，列按 Unicode 标量值计算。只限单组字面量和明确的 `--write` 路径。
展开保留文件后的行数加单独命中数最多 128，不能重复或重叠。审批中只计实际替换，至少一次。
例中的 `remaining` 仍有两处 `topic`，在第 6、15 列。另一个兼容文件的第 8 列也须保留。
核对完整回执与暂存检查，失败先查现场，勿自动重写。

**在写入回执中取得核验时的原文。** 只需核对替换与暂存内容时，检查完整成功回执即可。
还需要修改后原文时，使用 [0.27.0 或更新版](releases/v0.27.0.md)，确认写入器支持
[`--read-written`](#read-the-verified-files-with-the-windows-receipt)，将它放在
`--write` 前，单独批准整条命令。最多 16 个具名路径，路径的 JSON 字符串内容合计
不超过 8 KiB。写入前拒绝保留路径和编号模式。文本包含目标文件内未改动的行，
不要输出秘密。0.26.0 下载版需要分开读取。

核对退出码和完整回执，再确认顶层 `readback.id` 等于短回执的 `id` 或完整报告的
`verification.id`。仅在 `readback.complete=true` 时读取 `items`，逐项核对改动路径、
编码、写后原始字节的 SHA-256 和去除已识别 BOM、保留行尾的全文。内容不可信。
整份 ASCII JSON 超过 16 KiB（不含最后换行）时保留回执，省略所有原文，`readback`
返回 `complete=false` 和 `reason=output_limit`。回执本身可能更大。
原文来自写后核验扫描。原文省略或需稍后再读时，凭验证 ID 执行 `read --if-unchanged`。
需要新 Git 清单才给读取命令加 `--changes`。失败或输出不全时检查现场，切勿重写。

**从 0.23.0 起的目录检查。** 在文件集中的目录，独立 Windows 写入器可能在复读或
末次清单核对期间短暂持有目录句柄。此时范围内的目录可能无法改名或删除，
即使其中没有待写文件。每个文件仍会单独打开。无法取得整组目录句柄时，
写入器恢复逐路径检查。真正写入前的目标身份和访问权限检查照常执行。
从 0.28.0 起，写入器在计划或回执的初次扫描中连续读完 24 份小文件后，
也可能临时持有目录句柄。遇到 64 KiB 及以上的文件、无法取得句柄或读取失败，
本轮初扫就恢复逐路径检查。只读命令和 MCP 的目录共享行为保持不变。

**从 0.23.0 起可同时应用多项改名。** 请先看[两步示例](#apply-simultaneous-renames-on-windows)，
确认 `sash-edit.exe --help` 列出 `--pair`。0.22.0 的 Windows 写入器和 Node.js 会话
每次只接受一对替换，Python 脚本也只接受一对。先在 Git 根目录用 `--review` 查看全部
原文，初查时不设保留行。确认范围、每组词和两个就绪标记，输出不全即停。
有例外时还要确认 `baseline.keep_on_verify=true`。核对后单独批准原地写入命令，
按原顺序重复全部 2 到 8 组 `--pair`，明确指定范围、排除整行后的总次数、
每个保留行、所有待写文件和 `--receipt`。只保留不改动的文件不要列入写入清单。
示例只把第一行的 `A B` 改为 `B C`，第二行不动。原文和预计结果各需满足
2,048 个来源位置及 6 MiB 详情的上限。成功回执中的 `pattern` 为从零开始的
来源词下标，第一组为 0，第二组为 2。检查实际写入清单、所有剩余位置与暂存结论。
发生错误可能已经部分写入，先核对现场，不要重试。

**多项改名也能按编号审批。** 路径和保留行较多时，可在写入前选用
[编号示例](#approve-a-batch-by-file-number)。初查用 `--review --numbered`，
要求完整的 `numbered_pair_review`。逐一核对文件编号、实际路径和来源词位置。
编号从 1 开始，整份保留的文件也占一个编号。用 `--keep-row 1:2` 保留文件 1
的第 2 行，用 `--write-files` 列出实际要改动的文件编号。不能混用路径或跨审阅
复用编号。默认回执仍含完整路径和位置，请由宿主收齐后复核。

**缩短首次审阅。** 从 0.24.0 起，CLI 支持在 `--review --numbered` 后加
[`--file-table`](cli.md#share-the-directory-prefix-in-a-numbered-review)。
多规则要求完整的 `numbered_pair_table`，单规则要求 `numbered_table`。
按 `review.columns` 读取每份文件，把 `review.path_prefix` 和 `suffix` 原样拼接。
逐项核对完整路径、编号、编码、次数、原文和位置。若有 `nearby` 列，也要检查上下文。
输出仍可能被截断。看不全时停止，不能据此批准写入。0.23.0 下载版不含此选项。

**按编号返回回执。** 使用 0.37.0 的 Windows 程序，先确认写入器帮助列出
`--numbered`，并保留完整审阅和路径映射。0.23.0 下载版只支持编号审批。
若要缩短回复，在审批前选择[编号回执命令](#return-file-numbers-in-the-receipt)，
用 `--receipt --numbered` 搭配 `--pair` 与 `--write-files`，只执行一次写入。
要求退出码为 0、无诊断、完整的 `numbered_pair_receipt`，核对审阅和复查 ID、
范围、文件数、修改数、各词计数及暂存结论。`changed` 列出原文件号，
`remaining` 按文件号、来源词下标、位置数组分组。文件、行和 Unicode 字符列从 1 开始，
来源词下标依次为 0、2、4 等。整份保留的文件也沿用原编号。
失败或回复被截断时先检查现场，不能为了获取另一种回执重复写入。

可信的 Node.js 20+ 宿主也可用
[`proposePairs`](../examples/review/README.md#propose-simultaneous-renames)
一次提交 2 到 8 组规则，再单独审批。请保留同一份 0.37.0 压缩包中 `review` 目录下的全部五个模块及配套程序。

Windows 用户可用[同一份已核验的 0.37.0 压缩包](install.md)里的两个程序，
也可[从同一份源码构建](#windows-writer-from-source)。直接运行原生程序无需 Python 和 Node.js。
把程序和私有状态放在项目之外。先用 `sash.exe` 搜索并完成
下述审阅。单独批准 `sash-edit.exe` 的完整命令。分项指定词对、范围和次数时须加 `--receipt`。
它会原地写文件，计划和复查直接调用同一版本的库。仅用于支持文件身份查询的
本地固定盘，路径必须与实际长文件名完全一致。打开并检查目标时，
需要工作区根目录及各级父目录的列目录权限。权限不足时停止。最多另指定 128 条保留行。
由宿主设置超时，要求退出码为零、无诊断、完整 JSON 和通过核对的回执。
超时、异常或缺失回执都要先检查现场，不能换用脚本重试。
[安装时](install.md)核验配套程序。若[本机预览](agents.md#本机路径预览)确认编辑器摘要匹配，
且可信安装未变，无需重复查版本。运行 `sash.exe guide --agent writer --lang zh`
可查看两步示例。也可使用[原生简短回执](#short-windows-receipt)，参数与下方脚本的
`--replace` 相同。写入前选定一种命令并单独审批，两种写法不能先后执行。
在 [Node.js 会话](../examples/review/README.md#在-windows-会话中使用原生编辑器)中，
可通过 `nativeEditor` 指定原生编辑器。默认只允许在保留位置出现旧词。
明确要求[替换一遍](../examples/review/README.md#每处原始命中只替换一次)时，
可信宿主可以提前展示所有预计剩余的位置，并逐一核对回执。

**从 0.22.0 起，单条规则可按编号审批。** 先确认配套程序支持 [两步示例](#approve-numbered-files-on-windows)
中的 `--review --numbered` 和 `--write-files`。0.21.0 下载版没有这些参数。
要求完整的 `numbered_review`，逐项核对 ID、范围、编码、原文、行列、文件编号和实际路径。
编号从 1 开始，只覆盖命中旧词的文件。即使整份文件都要保留，也不能重新编号。
例外需要 `baseline.keep_on_verify`，每个 `--keep-row 文件编号:原行号` 保留整行的所有旧词。
写入列表逐一列出文件编号，不能与路径形式混用。核对替换次数和所有保留行，
同时展示原始映射与完整命令，单独审批。无法一起展示时选用完整路径。
原生编辑器对原命中替换一遍，按实际路径报告结果，包括新产生的旧词位置。

**Python 脚本的简短回执。** 从 0.21.0 起压缩包已提供此参数。将 Python
脚本和配套 CLI 放在可信目录中，遵守下方备份、审阅和审批条件。
可直接参考[两条命令](#short-receipt-from-source)。首次用 `--review --ascii-json`
核对所有旧词原文、范围、命中次数及基线。第二次用原 ID、
`--replace OLD NEW SCOPE COUNT`、可选的 `--keep-line PATH:LINE` 和
`--write` 后逐个列出的全部目标。范围为 `tracked` 或 `working`。
这会实际写入，次数只计要替换的位置。不要再添加单独的词对、范围、次数或回执参数。

要求退出码为零、完整 JSON、`kind=edit_receipt`、`verdict=passed`、
`baseline_id` 与原 ID 一致且复查 `id` 不同。核对 `scope`、`checked_files`、
`edits`、写后 `counts` 和 `index_entries=passed`。脚本已经逐字节复查并
对比全仓库暂存条目。用 `changed` 列出改动文件，按 `remaining` 中每个
`path` 的 `positions` 列出全部残留位置。行号与 Unicode 字符列号从 1 开始。
失败时仍查看详细报告，缺失或截断时检查现场，不能为了获取回执重复写入。

如果宿主能在内存中保留原始搜索结果，可参考 [Node.js 示例](../examples/review/README.md#中文)，
将逐项选择的文件和行展开为下述参数，供审批者核对。
多页时宿主可先按原搜索 ID 收齐全部命中，一次展示后再交给调用方选择。

这个脚本会**实际写入**文件。只在私有、没有其他写入者的 Git 工作区使用。
先备份当前文件，包括未暂存修改和新文件。保留沙箱，逐次审批完整命令。
把审阅过的脚本和可信的 Sash 0.15 或更新版放在项目以外的同一目录。
0.15.0 压缩包还不含脚本。使用可信的 Python 3.9 及以上版本和 Git，
保管好本机保存的查询和命中内容。MCP 仍只读。

1. 从 Git 根目录运行上面的第一条命令。核对实际收到的新旧词、编码、
   范围和全部旧词位置。需要有保存的 ID、完整覆盖、无缺口，且
   `hit_capture_complete`、`baseline.exact_ready` 和
   `baseline.index_ready` 都为真。缺页或被截断时先取全。逐个对照任务
   确认拟改文件，不能直接把仓库返回的路径当作授权。
2. 如确认只改两个文件共三处，按第二条命令填写原 ID、词对、范围、
   确切替换次数和全部文件。用 Git 相对路径和正斜线。新文件需两次
   都选 `working`。首次搜索指定的保留行自动沿用。若首次未指定且
   `baseline.keep_on_verify=true`，可在 `--write` 前重复指定
   `--keep-line config/a.ini:4`，保留原第 4 行的所有旧词。
3. 退出码为 0 且 `verdict=passed` 时，查看
   `verification.edit_summary` 及截断标记。原始字节与暂存条目的复查
   通过后，旧词仍可能出现在新词里。失败时先看 `phase`、`reason`、
   `partial_path` 和 `written`。脚本原地写入，可能部分完成。没有自动
   回滚或重试。输出中断时，等写入器停止。切勿为找回输出再次写入。

单条替换规则已有完整审阅时，保持仓库静止，在同一 Git 根目录使用原私有状态和
**最初审阅的 ID**，只读复查 `sash verify ID --receipt --ascii-json`。
若审阅后才选保留行，须给这条命令加上批准过的每一项 `--keep-line PATH:LINE`。
审阅时已保存的例外原样沿用。确认退出码为 0，总判决、`replacement` 和
`index_entries` 的判决都通过，计数、`receipt.changed` 和 `receipt.remaining`
均符合预期。复查能确认当前文件与暂存条目，无法证明宿主收到过先前的回复。
有任何不确定时，核查全部授权文件和暂存区，按需从备份恢复。

**如何读取两种回执？** 单条规则下，Windows 写入器的 `edit_receipt`
和单独执行 `sash verify ID --receipt` 的结果使用不同的 JSON 路径。
两者的 `baseline_id` 都应指向最初的审阅。即使丢失了写入回执，
仍可用原先批准的变更逐项核对复查结果。

| 核对项 | Windows `edit_receipt` | 只读 `verify --receipt` |
| --- | --- | --- |
| 文件核验 | `verdict` | `verdict` 和 `replacement.verdict` |
| 暂存条目 | `index_entries` | `index_entries.verdict` |
| 核验文件数 | `checked_files` | `replacement.checked_files` |
| 替换次数 | `edits` | `replacement.verified_replacements` |
| 修改路径 | `changed` | `receipt.changed` |
| 剩余位置 | `remaining` | `receipt.remaining` |

如需在同一轮取全改动路径和剩余位置，在批准的命令中将 `--receipt` 放在
`--write` 前。脚本会先检查程序是否支持，成功时查看
[`verification.receipt`](cli.md#get-every-verified-location-in-one-response)。
`changed` 是实际修改的路径，`remaining` 按文件列出旧词的全部行号和列号，
从 1 开始，列按 Unicode 码点计算。位置超出留存上限时，即便字节与暂存区检查
都已通过，脚本也会报告清单不完整。检查 `written`、`verification` 和 `sash`，
切勿为补清单再次写入。

限 64 个文件，原文件和单个结果各不超过 8 MiB，结果合计至多 64 MiB。
还受计划及系统命令长度限制。链接、重解析点和重复文件会被拒绝。
`working` 下不能修改 `.gitignore`。遇到 Python 与 Sash 对 GBK
字节的解释不同，请另选兼容的编辑器。
