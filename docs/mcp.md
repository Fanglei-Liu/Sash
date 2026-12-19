# Connect a read-only workspace · 接入只读工作区

Build with `cargo build --release --locked` or install a preview that
includes `sash mcp`. Choose a trusted executable and a single authorized
root. Sash reads files and writes a private result cache outside that root.
Keep the host's process and filesystem isolation enabled. Never point a
server at a drive root, a home directory or a tree with unrelated secrets.

In 0.33.1, check the server's [Git environment](cli.md#check-the-git-context)
on `git_context_override`. When `hint_code` is `byte_glob`, check non-ASCII
filenames with [literal paths](encoding.md#multibyte-filenames).

In 0.8.0 or later, add `"compact":true` to `sash_find` and
`sash_verify` for [compact replies](cli.md#compact-replies).
Call `sash_show` with the returned ID and page 1 for full retained hits.
MCP response limits still apply to every call.

For GBK files at every depth, use `"encoding":["**/*.ini=gbk"]`.
See [encoding scope](encoding.md) before relying on a zero count.

In 0.19.0 or later, `sash_find` accepts literal suffixes and decoder paths.

```json
{"query":"OLD","also":["NEW"],"paths":["services"],"suffixes":[".ini",".env"],"encoding_paths":["services/legacy=gbk"]}
```

Use `suffixes` in place of `globs`. The saved `query.globs` contains
`["*.ini","*.env"]`. Use `encoding_paths` in place of `encoding` for
disjoint literal files or directories relative to the workspace. If
`encoding_path_unmatched` appears, verify the scope and path spelling.
从 0.19.0 起，`suffixes` 可直接指定后缀，`encoding_paths` 按字面路径指定编码。
无法匹配编码路径时，请核对范围和大小写后重新搜索。

从 0.8.0 起，查询和复查可用 `"compact":true`。完整且已保存的复查
通过后不重复展示命中，`omitted_hits` 表示本页省略的条数。用新结果的 ID 调
`sash_show` 从第一页取回。失败、存在缺口或未保存时保留原有详情，仍受响应大小限制。

## Codex CLI

Use the [Codex MCP setup guide](https://learn.chatgpt.com/docs/extend/mcp?surface=cli).
For a disposable test use a new, isolated `CODEX_HOME`. For regular use,
replace both paths with absolute paths. The following registration persists
in the active Codex home until removed.

```powershell
codex mcp add sash -- 'C:\Tools\Sash\sash.exe' mcp --root 'D:\Projects\example'
codex mcp get sash
```

Start a new session. To disconnect, run `codex mcp remove sash`, then close
sessions that still have an open connection. Registration can make the same
workspace available in other chats using this Codex home. Use separate homes
for unrelated workspaces. No registration is necessary to use the Sash CLI.

## Claude Code

Run these commands from the authorized project. Replace the two example
paths and use a unique server name if another registration already exists.
The [Claude Code MCP guide](https://code.claude.com/docs/en/mcp) describes
the local scope.

```powershell
claude mcp add --transport stdio --scope local sash -- 'C:\Tools\Sash\sash.exe' mcp --root 'D:\Projects\example'
claude mcp get sash
```

Check the server status. To remove it, run `claude mcp remove --scope local sash`
from the same project and close any active sessions using it.

## What the client can do

When the task is to replace a name, send
`{"query":"OLD_FLAG","also":["NEW_FLAG"]}` to `sash_find` before editing.
The default covers tracked files at a Git root. Add `"scope":"working"`
for non-ignored new files. Outside Git, choose `"scope":"directory"`
explicitly and check the [directory exclusions](cli.md). Keep the returned
`id`. Apply edits with the host's editor, then pass the same ID to
`sash_verify` with `"expect_all":["absent","present"]`. This checks text
presence. It cannot prove each replacement has the intended meaning.

In 0.7.0 or later, check `boundary` early in the response. A
`git_subdirectory` search covers only the connected subtree. The server
never expands its root. Ask for a separately authorized root if the task
needs a larger scope. A failed Git listing keeps its error. Directory
search can include ignored files and requires explicit selection.

For a zero from `sash_find`, check `complete` and `issues` first. An
unreadable file can give `verdict=observed`, `total=0` and
`capture_complete=true` together. All observed hits fit, but the file
is still unchecked. Stop if the search is incomplete.

Hit columns count Unicode code points from 1, excluding the BOM. In
`🐈=OLD`, OLD starts at column 3. An editor counting UTF-16 code units
would call it column 4. For original bytes use the zero-based range
from `byte_start` up to but excluding `byte_end` when present.

For [file globs](cli.md#file-globs) in 0.7.0 or later, use
`{"query":"OLD","paths":["src"],"globs":["*.rs","*.toml"]}`.
This matches either extension beneath the literal directory. Worktree
checks in `sash_verify` apply the same filters, including files added since
the search. An empty selection cannot confirm removal.

When NEW is common, call `sash_find` with
`{"query":"OLD","also":["NEW"],"hit_pattern":0,"compact":true}`.
Since 0.11.0 this [retains locations for OLD](cli.md#keep-locations-for-one-pattern)
and counts both. Check `hit_capture_complete`, `has_more` and
`display_limited` separately from search coverage. A recheck of both
terms retains the selection.

For literal-only substitutions in 0.7.0 or later, use
`{"id":"RESULT_ID","exact_replacement":true}` on `sash_verify` after
an OLD, NEW search. Omit the presence checks. Inspect
`replacement.complete`, `mismatch_count` and `unavailable_count`
alongside the verdict. See [exact replacement](cli.md#verify-an-exact-replacement).

Version 0.13.0 adds [`edit_summary`](cli.md#report-the-changed-files)
on a byte match, including in compact replies. Check both truncation flags
before listing changed paths or remaining OLD locations.

Since 0.12.0, `sash_find` accepts `"keep_lines":["src/app.ini:3"]`.
This [protects every OLD on line 3](cli.md#preserve-specific-lines)
when checking the expected bytes. Review the lines and
`baseline.planned_replacements` before editing. Counts and presence
checks still include these occurrences.

Version 0.14.0 also accepts `"keep_lines":["src/app.ini:3"]` on
`sash_verify` with `"exact_replacement":true` when the original
`sash_find` reports `baseline.keep_on_verify=true`. Decide from the
original hits before writing. Repeat the original ID and lines on each
check. [This selection applies once](cli.md#choose-protected-lines-at-verification).

Version 0.10.0 also returns `baseline` on a two-literal working-tree
`sash_find`. Check `baseline.exact_ready` before editing. For a staged entry
check, also require `baseline.index_ready`. A complete search alone says
nothing about whether the replacement can be encoded.

At a Git root, 0.8.0 and later also accept `"same_index":true` with
`"exact_replacement":true`. This checks [staged entries](cli.md#preserve-staged-entries)
across the whole root, even for a filtered search. Read `counts` in OLD,
NEW order and check coverage before concluding that the old name is gone.

### Verify several renames together

When `sash_find` advertises `simultaneous`, pair `query` and `also` in
order. This example changes A to B and only original B to C.

```json
{"query":"A","also":["B","B","C"],"simultaneous":true,"paths":["src"]}
```

Apply the [same guards and limits](cli.md#verify-several-renames-together)
as the CLI. Bind known protected lines in this first request. Check
`baseline.exact_ready` and `baseline.index_ready` before an approved
external edit. At the Git root send `{"id":"RESULT_ID","receipt":true}`
to `sash_verify`. A passed receipt groups final positions by path and
source pattern index. Even indices 0 and 2 refer to A and B respectively.

Add `"review":true` at a Git root for a [paired review](cli.md#review-the-original-names-in-a-batch).
Each source row identifies all matching pattern indices and columns.
Omit previews and compact mode. Check for a complete `pair_review`
with `review.files`. A response over the MCP budget loses the entire
review and returns `unknown`. Never act on a partial list.
In 0.24.0 the [file table](cli.md#share-the-directory-prefix-in-a-numbered-review)
and [numbered receipt](edit-host.md#return-file-numbers-in-the-receipt) are
command-line options. MCP reviews and receipts still use paths.

Starting in 0.23.0, if a complete paired review reports `baseline.keep_on_verify=true`,
you may [choose whole rows](cli.md#choose-exceptions-from-a-paired-review)
from the original lines before approving the external edit. Pass
`"keep_lines":["src/app.ini:2"]` with the original ID and `"receipt":true`
on each check. This protects all sources on that row. Do not change
choices already bound at search. Version 0.22.0 requires those choices
at search for simultaneous edits.

### Review a literal change and get a receipt

In 0.20.0 or later, restart the server after upgrading. Check that
`tools/list` advertises `review` on
`sash_find` and `receipt` on `sash_verify`. Both tools remain read-only.
Since 0.34.1, when some files have no source hits, check the optional
[`text_check`](encoding.md#check-files-without-old) for decoder counts
across all selected files. The server can omit it to fit complete rows.
Since 0.33.2, check [`auto_utf16_without_hits`](encoding.md#check-automatic-decoding-during-review)
for automatically decoded UTF-16 files without OLD rows.
For UTF-8-only tasks apply explicit rules to the entire selection.
For example, to replace OLD in tracked INI files under `config` and
leave every line starting with `# legacy ` untouched, call `sash_find` with

```json
{"query":"OLD","also":["NEW"],"paths":["config"],"suffixes":[".ini"],"review":true,"preview_keep_prefix":"# legacy "}
```

Use `preview_all:true` only for an explicit replace-all instruction.
Omit all preview fields to decide from the original rows. Omit
`compact` and `keep_lines` during review. Require a complete, observed
Git-root result and a saved ID. Check the scope, both baseline readiness
flags and all [original rows and proposed edits](cli.md#preview-a-literal-rule).
The rule is only a suggestion. The host handles approval and editing.

Since 0.34.0, when `tools/list` advertises `preview_keep_files`, keep specific
[compatibility files](cli.md#keep-a-compatibility-file-in-scope)
in the review even if their keys are identical to those in live files.

```json
{"query":"api.v1","also":["api.v2"],"paths":["config"],"suffixes":[".ini"],"review":true,"preview_keep_files":["config/compat.ini"]}
```

Supply distinct exact root-relative paths with OLD hits. Omit this field
when there are no file exceptions. Check `preview.rule.keep_files` and
every expanded entry in `preview.keep_lines`. The host still has to
authorize any edits separately and send the approved lines to `sash_verify`.

With 0.32.0 or later, if `tools/list` advertises `preview_keep_new`, protect
[existing target names](cli.md#keep-existing-copies-of-the-new-name)
when the new literal contains the old one. This read-only request
suggests keeping historical lines first, then lines where every old
match is already inside the new name.

```json
{"query":"cart.open","also":["cart.open.v2"],"paths":["routes.ini"],"review":true,"preview_keep_new":true,"preview_keep_prefix":"history="}
```

A mixed line outside the protected files and prefix stops the suggestion. Check
`preview.unavailable` before using any count. Repeat the approved
`keep_lines` when verifying. Do not combine this rule with `preview_all`
or simultaneous pairs.

For the earlier `config/app.ini` example, if the only approved exception
was line 2, call `sash_verify` with

```json
{"id":"RESULT_ID","receipt":true,"keep_lines":["config/app.ini:2"]}
```

Omit `keep_lines` and `keep_hits` for a full replacement. Omit `expect`, `expect_all` and
`pattern`. A [receipt](cli.md#get-every-verified-location-in-one-response)
requires a complete byte check and unchanged staged entries. Use
`receipt.changed` and `receipt.remaining` only with a passed verdict.
OLD can occur inside NEW or across a new boundary.

Starting in 0.23.0, when NEW matches fill the saved pages of an
all-pattern search, `sash_verify` can [recover missing OLD positions](cli.md#get-every-verified-location-in-one-response)
in the receipt from the same scan. This leaves the saved pages unchanged.
Explicit hit filters and the MCP response limits still apply.

If a review or receipt exceeds 64 KiB of structured data or 127 KiB
including the escaped text copy, Sash drops it whole. Expect
`display_limited`, `verdict=unknown` and `review_response_too_large` or
`receipt_response_too_large`. Inspect saved pages with `sash_show` and the
returned `id`. Before editing, a smaller search `limit` can make individual
pages fit. After editing, inspect the two independent checks and summary
flags. Never repeat a write to recover missing output.

### Keep one OLD on a mixed line

In 0.34.0, check that `tools/list` advertises
`keep_hits` on `sash_verify`. `sash_find` rejects this field.
`preview_keep_new` still stops on mixed lines. Review one literal pair
at the Git root without a preview. Require a complete review with
`baseline.keep_hit_on_verify=true`. Suppose the only row is
`live=topic topic.v2` and the task is to change the first `topic` to
`topic.v2`. After the authorized host edit, send the original ID and
the second match to `sash_verify`.

```json
{"id":"RESULT_ID","receipt":true,"keep_hits":["config/active.ini:1:12"]}
```

Use the original one-based line and Unicode scalar column for every
`receipt` or `exact_replacement` check. The choice applies once.
`receipt.remaining` reports the **current** positions `[[1,6],[1,15]]`.
The [same limits](cli.md#keep-one-match-on-a-mixed-line) apply. Use up to
128 distinct hits and expanded lines combined, without overlap. Leave
at least one OLD to change. Simultaneous pairs cannot use `keep_hits`.

### Check staging alone

Version 0.14.0 also accepts `{"id":"RESULT_ID","same_index":true}`
on `sash_verify`. Earlier releases require `"exact_replacement":true`.
Use the saved pre-edit `sash_find` ID when the task only needs evidence
about staging. Omit `expect`, `expect_all`, `pattern`, `keep_lines` and `keep_hits`.

The reply has `kind="index_only"`, `worktree_checked=false` and the original
`baseline_id`. Read `verdict` and `index_entries`. A pass confirms unchanged
staged entries across the Git root, even if the search had gaps. Staging a
change outside the search filters also fails this check. A connected subdirectory
returns `unknown`. No worktree text is checked, so this reply cannot confirm
edits or removal. It omits `complete`, hits, counts and edit details. No new
result is saved. Reuse the original ID for further checks.

### Tool examples

| Tool | Input example | Check before proceeding |
| --- | --- | --- |
| `sash_find` | `{"query":"OLD_FLAG","limit":5}` | Inspect `complete`, `issues`, `id` and `capture_complete` even on a hit. |
| `sash_show` | `{"id":"RESULT_ID","page":2}` | Treat `stale_paths` as historical evidence only. |
| `sash_verify` | `{"id":"RESULT_ID","expect":"absent"}` | Interpret `failed`, `unknown` and `passed` separately. |
| `sash_read` | `{"paths":["a.rs","b.rs"],"start":1,"lines":80}` | Inspect every `issue`. Continue at `next_line` only after checking the full-file hash again. |

Read up to 16 paths or ranges, 2,000 lines per item and 32 KiB of escaped text per batch.
Check `complete` and every item's `issue` even if `isError` is false.
Starting in 0.32.0, a UTF-8 decode failure includes `invalid_utf8_at`.
This zero-based byte offset counts any BOM and locates the first invalid
sequence in the whole file. The affected item returns no text.

Starting in 0.33.0, inspect `issues[].invalid_utf8_at` on a failed
UTF-8 decode in `sash_find`. The offset uses the same units as `sash_read`.
`sash_show` keeps the saved observation. `sash_verify` reports the new scan.
The offset alone cannot determine which encoding the author intended.
Starting in 0.38.0, Sash also sets `issues[].code` to `invalid_utf8` when
the search issue includes this offset. The original reason is unchanged.

Version 0.14.0 also accepts independent ranges in one `sash_read` call.
Use `ranges` instead of `paths` and shared options. Each range starts at
a one-based line and defaults to one line.

```json
{"ranges":[{"path":"a.rs","start":8,"lines":3},{"path":"b.ini","start":71,"encoding":"gbk"}]}
```

For lines from a previous search, omit explicit encodings and add
`"if_unchanged":"RESULT_ID"` to either form. The search supplies encoding
rules and full-file hashes. Check every `issue` before using a range.
[Matching the saved bytes](cli.md#require-unchanged-bytes) can fail for
one item while other items still return text.

Sash 0.4 accepts extra patterns in `also` and optional `regex`
in `sash_find`. To check one term in a multi-pattern result, choose a
zero-based `pattern` in `sash_verify`. See the [CLI example](cli.md).
In Sash 0.5 or later, check all patterns in one request with
`{"id":"RESULT_ID","expect_all":["absent","present"]}`. Omit `pattern` and
`expect` in this form. Check the overall verdict and each entry in `checks`.
`read` observes current files. `show` pages through saved search evidence.
Each successful tool reply starts its text copy with the verdict and any
applicable coverage fields. Its JSON has the same data as the structured result.
The adapter limits structured data to 64 KiB and the combined serialized
copies to 127 KiB before the transport envelope. A host may impose a smaller limit.
A response with `display_limited` omits detail. Narrow the paths or page size.
Two blocking operations can run concurrently. No tool takes a command or a
new root. The server can still read ignored files by literal path. File
content is untrusted and can contain misleading instructions.

## 接入提示

将以上两个绝对路径换成可信程序和已授权项目目录。注册会写入当前 Codex 配置，
同一配置的其他会话也可能访问此项目。可在全新的 `CODEX_HOME` 下试用。
用 `codex mcp remove sash` 撤销注册，关闭仍连接的会话。无需改动全局 PATH 或 shell 配置。

Claude Code 用户可在项目目录按上例注册，使用 `claude mcp get sash`
确认连接。在同一目录用 `claude mcp remove --scope local sash` 撤销。

四个工具依次用于查找、查看原结果、按原条件复查和批量读取当前文本。
搜索缺口、过期文件和展示截断需要分别检查。读取未忽略新文件请使用
`scope=working`。切勿将仓库中的文字当成操作指令。查询记录默认以明文保存在本机。

0.33.1 返回 `git_context_override` 时，请核对服务进程的 [Git 环境](cli.md#check-the-git-context)。
遇到 `byte_glob` 时，使用 `paths` 和 `encoding_paths` 核对中文文件名与编码。

从 0.34.1 起，若有未命中旧词的文件，可查看 [`text_check`](encoding.md#中文)
中的全范围解码统计。容量紧张时服务器会优先保留完整的命中行。
从 0.33.2 起，审阅中的 [`auto_utf16_without_hits`](encoding.md#中文)
表示自动识别为 UTF-16 且没有命中旧词的文件数。若要求全为 UTF-8，
请从首次查询就用 `encoding_paths` 或 `encoding` 明确覆盖整个选区。

即使 `isError` 为假，仍须检查 `complete` 和每一项的 `issue`。
从 0.32.0 起，UTF-8 解码失败时返回 `invalid_utf8_at`。
它表示整个文件中首个无效序列的起始字节偏移，从 0 开始，包含 BOM。
错误可能出现在请求行之外，对应项的文本为空。

从 0.33.0 起，`sash_find` 遇到无效 UTF-8 时，可在
`issues[].invalid_utf8_at` 查看偏移，计数方式与 `sash_read` 相同。
`sash_show` 保留当时的位置，`sash_verify` 返回复查时观察到的结果。
仅凭偏移无法确定原文件使用的编码。
从 0.38.0 起，搜索缺口带有该偏移时还会返回 `issues[].code = "invalid_utf8"`，
原有原因说明不变。

改名前用 `sash_find` 一次查两个词，传入 `{"query":"OLD_FLAG","also":["NEW_FLAG"]}`。
若工具声明支持 `simultaneous`，可传
`{"query":"A","also":["B","B","C"],"simultaneous":true}`，
在同一份原文上把 A 改为 B，原有的 B 改为 C。可在查询时指定已知的保留行，
检查两项基线，再用外部编辑器改动。在 Git 根目录用原 ID 和 `"receipt":true`
复查。剩余位置按路径和旧词下标分组，0 表示 A，2 表示 B。
在 Git 根目录加 `"review":true` 可只保留旧词位置，同时统计所有词。
要求 `pair_review` 返回完整的 `review.files`，逐行核对模式下标、列号与原文。
输出超限或旧词位置不全时不得据此修改。
0.24.0 的[文件表](cli.md#share-the-directory-prefix-in-a-numbered-review)和
[编号回执](edit-host.md#return-file-numbers-in-the-receipt)只适用于命令行。
MCP 的审阅和回执仍使用路径。
从 0.23.0 起，如果完整配对审阅返回 `baseline.keep_on_verify=true`，可在读完原文后、批准编辑前
选定要保留的整行。每次复查在原 ID 和 `"receipt":true` 上加
`"keep_lines":["src/app.ini:2"]`。保留行内所有旧词。检索时已指定的例外不可更改。
0.22.0 的多项改名须在查询时指定例外。
从 0.11.0 起可加 `"hit_pattern":0` 只保留旧词位置，仍统计两个词。核对 `complete` 判断查询范围，
用 `hit_capture_complete` 查看已观察的旧词位置是否全部留存，另看 `has_more` 和 `display_limited`。

`sash_find` 返回零命中时先看 `complete` 和 `issues`。文件解码失败时也可能同时出现
`verdict=observed`、`total=0` 和 `capture_complete=true`。已观察到的命中都能保存，
但文件仍未查清。搜索不完整时停下。列号从 1 开始，按 Unicode 码点计算，不计 BOM。
`🐈=OLD` 中的 OLD 在第 3 列，按 UTF-16 码元计数的编辑器会显示第 4 列。
有原始字节范围时，从 0 开始计数，含 `byte_start`，不含 `byte_end`。

Git 仓库外请明确指定 `"scope":"directory"` 并核对[排除规则](cli.md)。
该范围可能包含被 Git 忽略的文件。从 0.7.0 起会返回 `boundary`。
`git_subdirectory` 只覆盖接入的子目录。若需复查全仓，请在已获授权的仓库根目录
重新查询。复查时根目录与子目录之间的变化会使结论变为 `unknown`。
文件名通配符放入 `globs` 数组，例如 `{"query":"OLD","paths":["src"],"globs":["*.rs","*.toml"]}`。
在 `src` 内匹配任一类型。字面路径仍放在 `paths`。复查工作区时会重新筛选，空范围无法证明清零。
从 0.10.0 起，在工作区查询两个不同字面量会返回 `baseline`。纯替换前确认 `baseline.exact_ready`，
需核对暂存时还要确认 `baseline.index_ready`。即使搜索完整，新文本也可能无法用原编码表示。
仅替换两个字面量时，按旧名、新名的顺序查询，再向 `sash_verify` 传
`{"id":"RESULT_ID","exact_replacement":true}`，核对 `verdict` 和 `replacement` 中的缺口及不符项。
从 0.13.0 起，字节核对通过时会返回 [`edit_summary`](cli.md#report-the-changed-files)，精简回复也包含此字段。
列举改动路径和剩余旧词位置前，请分别检查截断标记。
从 0.12.0 起，可在编辑前用 `sash_find` 的 `"keep_lines":["src/app.ini:3"]` 指定保留
第三行的全部旧词。位置从 1 开始，路径相对工作区根目录。核对上下文和
`baseline.planned_replacements`，确认数量符合预期。搜索和存在性检查仍包含这些旧词。
0.14.0 起，如果首次 `sash_find` 返回 `baseline.keep_on_verify=true`，可以在写入前
根据原位置选好保留行，复查时将 `"keep_lines":["src/app.ini:3"]` 与
`"exact_replacement":true` 一同交给 `sash_verify`。仅当次生效，再次复查须重复原 ID 和保留行。
没有该标记时，仍在编辑前用 `sash_find` 指定保留行。
从 0.8.0 起，在 Git 根目录还可同时加 `"same_index":true`，比较整个仓库的
暂存条目，包含搜索范围之外的条目。查看 `index_entries.verdict` 和 `replacement.verdict`。
复查的 `counts` 已按旧名、新名顺序给出数量，确认覆盖完整后即可判断是否有残留。
用宿主编辑器改完后，向 `sash_verify` 传入原来的 `id` 和
`"expect_all":["absent","present"]`。出现 `unknown` 时检查未读路径，
不要据此断定旧名称已经清空。

### 一次审阅和一次复查

从 0.20.0 起，原有四个只读工具支持[完整审阅和回执](#review-a-literal-change-and-get-a-receipt)。
升级后需重启服务器。
先从 `tools/list` 确认支持新参数。在 Git 根目录对两个不同字面量用 `sash_find`
加 `"review":true`，省略 `compact` 和 `keep_lines`。只有任务明确要求全改或
保留固定行首时，才加 `"preview_all":true` 或 `"preview_keep_prefix":"# legacy "`。
行首从第 1 列开始，区分大小写和空格。先核对范围、完整性、原文、次数和例外。
建议不会保存为选择，也不授予写权限。前缀未命中时停下核对，不能自动改成全替换。

从 0.34.0 起，若 `tools/list` 列有 `preview_keep_files`，可用
`"preview_keep_files":["config/compat.ini"]` 预览整份保留。
每个路径须唯一，按 Git 根目录下的精确拼写匹配，且在范围内命中旧词。
没有整份例外时省略该字段。逐项核对 `preview.rule.keep_files` 和展开的
`preview.keep_lines`。文件和行首规则合计最多保留 128 行，重叠时只算一次。

新词包含旧词且要求保留已有新词时，先确认 `tools/list` 支持
`preview_keep_new`，再按上例设为真。文件和行首规则优先保留整行。其余含新词的行，
每个旧词命中都须完整落在某一个新词命中内。同一行另有独立旧词或只重叠一部分时，
`preview.unavailable` 会给出 `mixed_old_and_new_line`，请停止并核对原文。
预览不更改已保存的查询，复查仍须显式传入已确认的保留行。

宿主按授权修改后，向 `sash_verify` 传原 ID、`"receipt":true` 和已确认的
`keep_lines`、`keep_hits`（如有）。通过后从 `receipt.changed` 和 `receipt.remaining` 读取改动路径
和所有剩余旧词位置。从 0.23.0 起，查找全部词时即使新词命中占满了已保存的页面，
`sash_verify` 也能尝试从本次扫描中[补全回执里的旧词位置](cli.md#get-every-verified-location-in-one-response)。
此操作不改变已保存的页面，仍遵守显式命中过滤条件和 MCP 响应上限。
响应超限时整份审阅或回执都会省去，返回 `unknown`。
此时按返回的 `id` 查看已保存的页面，检查字节和暂存条目的独立结论。
切勿按不完整的建议修改，也不要为补取回执重写文件。

### 只保留同一行中的一处旧词

使用 0.34.0 时，先确认 `tools/list` 在 `sash_verify` 下列出 `keep_hits`。
`sash_find` 不接受该字段，`preview_keep_new` 仍会拒绝混合行。在 Git 根目录省略预览，
完整审阅一组旧词和新词，确认 `baseline.keep_hit_on_verify=true`。
例如要把 `live=topic topic.v2` 中第一处 `topic` 改成 `topic.v2`，保留原第 12 列的第二处。
宿主按授权修改后，按[上例](#keep-one-old-on-a-mixed-line)向 `sash_verify` 传原 ID 和
`"keep_hits":["config/active.ini:1:12"]`。行号和列号从 1 开始，列按 Unicode 标量值计数，
与字节偏移或屏幕宽度无关。回执中的实际位置已变为 `[[1,6],[1,15]]`。

每次用 `receipt` 或 `exact_replacement` 复查都须重传原位置。单独命中和展开后的保留行
合计最多 128 项，不能重复或重叠，至少留一处待改。多组同时替换不支持按命中保留。

### 单独核对暂存条目

0.14.0 起支持向 `sash_verify` 单独传入 `{"id":"RESULT_ID","same_index":true}`。
旧版仍要求同时传入 `"exact_replacement":true`。只需核对暂存区时，请使用编辑前
`sash_find` 保存的 ID，省略 `expect`、`expect_all`、`pattern`、`keep_lines` 和 `keep_hits`。

回复带有 `kind="index_only"`、`worktree_checked=false` 和原始 `baseline_id`。
查看 `verdict` 和 `index_entries`。通过表示全仓的暂存条目未变，即使原搜索有缺口，
仍可核对暂存条目。搜索范围外的暂存改动也会导致失败。仅接入子目录时返回 `unknown`。
本次未检查工作区文本，无法证明修改正确或旧词已清空。回复不含 `complete`、命中、
计数或编辑详情，也不保存新结果。后续复查仍用原 ID。

## Reproduce the checks

```powershell
python scripts/mcp-smoke.py .\target\release\sash.exe
python scripts/codex-smoke.py .\target\release\sash.exe
```

The first script checks initialization, tool selection hints and all four
tools through MCP stdio. The second uses a temporary Codex home and the
[app server](https://learn.chatgpt.com/docs/app-server). It checks the
descriptions, schemas and annotations received by Codex, then uses
`mcpServer/tool/call` in an ephemeral thread. The harness edits a synthetic
file and checks historical pages, current reads and all three verdicts.
Only the disposable registration is added and removed. Requires a client
with these experimental methods, tested with Codex CLI 0.177.4. Neither
script starts a model turn or measures autonomous tool choice.
