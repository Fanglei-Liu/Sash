# First call on Windows · 让 Agent 选对第一次调用

Choose one guide for the task and the tools the agent has. These commands
print short Markdown snippets. They do not change
the project, register a server or grant permission.

## Describe the installed tools

After [checking the installation](install.md) and the
[writer prerequisites](edit-host.md#before-using-the-host), list the trusted
absolute paths to `sash.exe` and `sash-edit.exe` from the same release. Keep existing
rules in `AGENTS.md` (Codex) or `CLAUDE.md` (Claude Code).

For repeated cross-file edits with exceptions, run `sash guide --agent writer`
once during setup. Review the printed instructions and place them beside
the paths. Start a new session. The guide shows the first search and the
separate write command. For example, if a review finds two occurrences
on one line in A and one each on protected lines in A and B, approve two
replacements, pass both `--keep-line` options and list only A after `--write`.

If you just want to describe the tools, you can use this line instead.

> Sash supports scoped literal search, reviewed replacements and verification of working files and staged entries on Windows.

The description grants no write access. Review the selected files and matches,
then get separate approval for the full write command. Verify the selected
file bytes and staged entries across the Git root. If the outcome is
unclear, inspect both before doing anything else. Never repeat the write.
For a [read-only MCP setup](mcp.md), skip this line and use the `mcp` guide.

## Choose the first command

If the host captures stdout, let it [read JSON directly](cli.md#reading-an-observation).
PowerShell assignment or `| ConvertFrom-Json` can fail when a restricted
host denies access to a .NET pipe. For a read, keep the arguments and
omit the output pipeline. Never repeat an uncertain write to recover output.

At a trusted Git root, use `sash find OLD --also NEW --review --brief --context 1`
when an adjacent line identifies the package or section. This can expose
neighboring text. Omit `--context 1` when it is unnecessary. Review
every OLD row in the complete `brief_review` and choose exceptions
before editing. With [`baseline.keep_on_verify=true`](cli.md#choose-protected-lines-at-verification),
use the original ID in `sash verify ID --receipt` and add
`--keep-line PATH:LINE` for each original line to keep. Check both
verdicts and the changed paths and remaining positions. Stop on gaps.
For a paged search use `--compact` separately from `--review`.

If the new name contains the old one, check whether existing copies
must stay unchanged. In [0.32.0](releases/v0.32.0.md), add
`--preview-keep-new` to a single-pair `find OLD --also NEW --review`
for that task. Inspect the suggested lines before approving the write.
Stop on `preview.unavailable`. A mixed line can require a finer edit.

When OLD or NEW contains double quotes, Windows PowerShell 5.1 or
PowerShell 7 in Legacy mode can drop them. With both programs from
[0.31.0](releases/v0.31.0.md), use [`--terms-stdin`](edit-host.md#preserve-double-quotes-in-a-rename)
to pipe a trusted JSON pair as UTF-8 with a BOM. Check the decoded
terms and every location. Get separate approval for the full write
pipeline. Never feed file contents or tool output to the writer.
In [0.33.0](releases/v0.33.0.md), add `--brief` after `--receipt` before
approval if you want a short success report for a single piped rule.
Check the same `edit_receipt` fields as for `--replace`.

In 0.25.0 or later, when you need both file contents and a list of
existing changes, start at a trusted Git root with
[`sash read config/a.ini config/b.ini --changes --ascii-json`](releases/v0.25.0.md).
Check both `cli_exit` values. The inventory covers the whole checkout.
Use plain `read` when you only need the text.

When filenames are unknown, Sash 0.29.0 can [read files with OLD hits](cli.md#read-files-discovered-by-a-review).
To see just the first line alongside the matches in each configuration file,
use `find OLD --also NEW --scope working --suffix .cfg --review --brief --read-matches --lines 1 --ascii-json`.
This can expose text beyond the matches. Stop on an incomplete read.
On 0.28.0, review first and use `read --if-unchanged ID` with those paths.

In 0.26.0 or later, if you already have the file list and the
rename rule, add [`--read-paths` to `find --review`](cli.md#read-named-files-with-a-review).
Add `--changes` only if you need the Git inventory. Check the review
under `proposal`, the requested results and any `next_line` before
seeking approval for an edit. In 0.27.0 or later, use
`--read-paths --lines 250` for longer files with short rows. The default
is 100 lines per file and the shared text budget stays at 32 KiB.
If the host limits replies by byte count, use
[`--page-bytes`](cli.md#fit-a-page-to-the-json-reply) in place of
`--lines` on 0.28.0 or later. Continue only unfinished paths
with the saved ID. Stop on issues, clipped JSON or a stalled continuation.

Starting in 0.23.0 on Windows, `sash.exe --help`,
`sash.exe find --help` and `sash-edit.exe --help` show the same short
example for a tracked replacement. Inspect the original lines before
seeking separate approval for the exact writer command.
A matching [short receipt](edit-host.md#short-windows-receipt)
already checks bytes in the selected scope and staged entries across the
repository. It cannot establish that unrelated files outside that scope
were untouched. With 0.22.0 use `sash.exe guide --agent writer`.
Starting in 0.38.0 the two CLI screens show just the quick start.
The [0.38.1 example](releases/v0.38.1.md) shows when to reuse the receipt
and when to verify again with the original review ID.
Open `sash-edit.exe --help` for the full examples, including multiple pairs,
quoted terms and reading back changed files.

For a single rule, suppose the second line of `src/a.ini` contains two
old examples to keep. Require `baseline.keep_on_verify`. Insert
`--keep-line src/a.ini:2` before `--write` and exclude both matches from
the count. Check both positions in `remaining` after the edit. The
writer checks its own plan. If you need the byte ranges **before**
approval, use [a read-only preview](cli.md#plan-literal-edits) with
the review ID and the same exceptions.

```powershell
sash.exe plan ID --keep-line src/a.ini:2 --ascii-json
```

Check the full plan, byte ranges, `planned_replacements` and
`index_entries.verdict`. Stop on missing or unexpected changes.

Starting in 0.24.0 all three Windows help screens also show a
[simultaneous rename](edit-host.md#apply-simultaneous-renames).
The 0.23.0 download already supports those commands.
Each rule applies to the original text. With `A` to `B` and `B` to `C`,
the original `A B` becomes `B C`. A new `B` in `verification.receipt.remaining`
can therefore be correct. For review only, stop after `find`. It saves
the baseline outside the checkout. If local storage is prohibited,
use a plain search with `--also` and `--no-store` instead of `--pair`
or `--review`. A plain search cannot authorize a write.

For a batch with long paths, Sash 0.24.0 offers
[`--review --numbered --file-table`](cli.md#share-the-directory-prefix-in-a-numbered-review).
Restore each path by concatenating `review.path_prefix` and `suffix`
literally. Keep the entire review with its ID. When using `--pair`
and `--write-files`, choose the writer's
[`--receipt --numbered`](edit-host.md#return-file-numbers-in-the-receipt)
before approval to reuse those numbers. If either reply is clipped,
stop and inspect the files and index before taking further action.

For an approved edit in a private, quiet checkout with a recoverable
copy, the optional [writers](edit-host.md) can consume a reviewed
search ID. Each writes only an explicit list and verifies in the same call.
The CLI and MCP never grant permission to use them.

| Available interface | Preview | When to use it |
| --- | --- | --- |
| Trusted Sash CLI available to PowerShell | `sash guide --agent cli` | Native commands, batch reads, migration checks and saved output |
| Same CLI, 0.13.0 or later | `sash guide --agent edits` | Literal changes across files while preserving staged entries |
| [Windows CLI and writer](edit-host.md#short-windows-receipt) from the same 0.21.0+ build | `sash guide --agent writer` | Review original lines, approve files and verify the result with the write |
| Windows CLI and writer from the same 0.30.0+ build | `sash guide --agent rename` | Replace a literal everywhere or keep lines with one exact prefix |
| Four [MCP tools](mcp.md) connected to this workspace | `sash guide --agent mcp` | Read-only search, pagination, file reads and verification |

For a literal rename across files, [0.30.0](releases/v0.30.0.md) offers
`sash guide --agent rename`. Preview the [English](rename.en.md) or
[Chinese](rename.zh-CN.md) instructions once during setup. Choose this
guide when every OLD should change or a single exact line prefix
identifies every exception. The example keeps both occurrences on line
2 of `src/a.ini` and the only OLD line in `src/b.ini`. Pass both
`--keep-line` values even though only `src/a.ini` needs a write.
The space at the end of `'# keep '` matters. Stop if the prefix
matches no OLD line. Never fall back to replacing all on a failed preview.

Use the writer guide when decisions depend on the file header or other
context. On 0.29.0 use `sash guide --agent writer`. The
[preview flags](cli.md#preview-a-literal-rule) already work on that release.

Use the [writer instructions](writer.en.md) only with a trusted
`sash-edit.exe` that supports `--replace`. At installation, check the
verified archive and make sure the two versions agree. Both tools need the
same private state outside the repository. Stop on a missing reply.

**When the receipt is enough.** For exit 0 and a complete
[`edit_receipt`](edit-host.md#short-windows-receipt), match `baseline_id`,
`scope` and `edits` to the approval. Check `checked_files`, final `counts`,
`changed` and every position in `remaining`. Require both `verdict` and
`index_entries` to be `passed`. You can now report changed paths,
remaining hits and unchanged staged entries without running Git again.
In the [selective edit](releases/v0.34.0.md), one replacement still
leaves three hits because the new value contains the old one.

The writer verified bytes in scope and compared repository-wide staged
entries with the review. For raw index bytes, status flags or a later
state, collect separate evidence at the required times.

If you need text beyond matched lines, use `--read-matches` or repeat
`--path FILE` with `--read-paths` during review. Use `--read-written`
before `--write` for updated text. These reads cover up to 16 files per
request. Check `readback.complete`, the requested paths and that
`readback.id` matches `id`. On a missing or uncertain result, inspect
the files and index. Never retry the write.

Use the guide emitted by your installed CLI. Since 0.22.0 the writer guide uses
[`--review --brief`](cli.md#shorten-a-successful-review). The 0.21.0 ZIP
emits its own guide for full reviews.

For a project focused on literal replacements with unchanged staging,
try the shorter [English](edits.en.md) or [Chinese](edits.zh-CN.md)
instructions with 0.20.0 or later. The new
[selection preview](cli.md#preview-a-literal-rule) and
[MCP review and receipt](mcp.md#review-a-literal-change-and-get-a-receipt)
are absent from 0.19.0. For a release use the guide printed by the
installed binary. Adjust the sample
path, suffix and encoding to the task. Automatic decoding accepts UTF-8
and either byte order of UTF-16 with a BOM. If all selected files under
`config` must be UTF-8, replace the sample GBK rule with
[`--encoding-path config=utf-8`](encoding.md#require-utf-8) before review.
The matching lines alone cannot establish the encoding of other files.
For a known BOM-less UTF-16 file, specify its byte order.
The example assumes every `.cfg` below `config/legacy` uses
GBK. For direct children only, replace `--encoding-path config/legacy=gbk`
with `--encoding 'config/legacy/*.cfg=gbk'`. The [encoding rule](encoding.md)
matches the relative path even when `--suffix .cfg` selects nested files.
For a selective edit, confirm that every old occurrence on
a protected line should stay. [See the limits](cli.md#preserve-specific-lines).
If Sash 0.14.0 or later reports `baseline.keep_on_verify=true`, decide
from the original hits and add `--keep-line` to the exact check. Otherwise
set it on `find` before editing.
Check every target before the first write. The same string can begin
at a different column on each line. Match on character boundaries using
the file's encoding. A recheck cannot undo partial writes.
Where permissions allow, run preconditions, host edits and verification
in one host call. Stop on failed preconditions or writes. If you skipped
edits, [check staging separately](cli.md#check-staging-after-a-stop)
without claiming anything about working files.

In 0.15.0 or later, consider a [byte plan](cli.md#plan-literal-edits)
when all OLD locations are needed and a host can consume the full JSON.
Use `find OLD --also NEW --plan --ascii-json` if the rule is settled.
Use `plan ID --ascii-json` if an earlier search must still match.
Keep ordinary hits for line review or small edits. An editor with its own
checked patch facility can already handle many of these cases.

A complete exact pass already checks the selected bytes. With
`--same-index` it also checks the staged entries across the Git root.
Inspect additional files or run tests when the task needs evidence
outside that result. A saved page alone cannot verify a later edit.

Review one snippet. Adjust executable paths and commands to the project.
If useful, merge the relevant lines into the existing project instructions
for [Codex (`AGENTS.md`)](https://learn.chatgpt.com/docs/agent-configuration/agents-md)
or [Claude Code (`CLAUDE.md`)](https://code.claude.com/docs/en/memory). Preserve existing
instructions. Start a new session in the project. To undo the change, remove
the added lines and start a new session.

For an ordinary command with simple arguments, use the host's native tool.
When a matching line needs a label, ask for that context on the first
call. For example, `sash find 0.8.0 --also 0.9.0 --path Cargo.lock --context 1 --compact`
can return the line with the package name beside a version in a Cargo
lockfile. MCP callers can add `"context":1` to `sash_find`. Check that
the lines identify the intended package and that you have a saved ID
before relying on a later recheck. Context may include sensitive text.

Choose scope and any known encoding on the initial search, for example
`--scope working --encoding 'legacy/*.ini=gbk'`. Save the `baseline`
flags from `find`. A `show` page gives the original hits, without those
flags. For a literal swap that must leave staging unchanged, check both
verdicts in [one exact verification](cli.md#preserve-staged-entries).
Keep presence checks separate.

If the host's argument handling is uncertain, run the
[fixed shell sample](cli.md#check-the-current-shell-invocation) once
from the agent's own command tool before sending fragile values.
When you need one absolute path, inspect a single application before use.
Multiple Git installations can make `(Get-Command git.exe -CommandType Application).Source`
an array. Check that the selected path and version are the intended ones.

```powershell
$git = @(Get-Command git.exe -CommandType Application -ErrorAction Stop)[0].Source
$git
# After reviewing the path, check the version.
& $git --version
```

For Windows PowerShell 5.1, Legacy or unknown argument modes, watch for
empty arguments, embedded double quotes and paths with spaces and a trailing
backslash. A direct call may lose values even with a successful exit.
Quote flags such as `'-Clinker-flavor=ld.lld'` even in PowerShell 7.
See the [fixed command tests](../evals/README.md#powershell-command-selection).
For fragile PowerShell arguments, see the [tested UTF-8 example](run.md#choose-the-argument-source).
Approve the entire invocation, including the input array. Avoid blanket
approval of an execution wrapper. The MCP server cannot run commands.

## Private Windows preview

For a new session, you can give the agent one snippet containing the two
absolute paths and the complete `writer` or `rename` guide. This option
requires 0.35.0 or later. The 0.34.1 download prints portable guides only.

Use a trusted installation outside the project. First [verify both programs](install.md)
from the same build. With `$tools` set to that directory, preview the text in
PowerShell. The ASCII JSON pipe also works with Windows PowerShell 5.1.

```powershell
& (Join-Path -Path $tools -ChildPath 'sash.exe') guide --agent writer --local-paths --ascii-json | ConvertFrom-Json | Select-Object -ExpandProperty guide
```

Review the output before sharing it with the agent. Paths can include your
username. Keep them out of shared project files and public logs. Preserve
existing instructions and require separate approval for each write.
The preview leaves files, PATH and the clipboard alone.

In a [package build](../scripts/package.ps1), the CLI compares the size
and SHA-256 of the adjacent writer with the values built into the CLI.
If the preview confirms a match and the verified installation stays
unchanged, skip separate version calls. The check applies at preview time.
It cannot authenticate the CLI or guarantee what a later command will run.
On `local_writer_check_failed`, stop and extract the entire verified ZIP
into a fresh directory. Do not run the suspect writer.

A plain Cargo build has no expected digest. Its preview checks for a
regular file and asks you to verify the pair independently. Neither
preview runs the writer or looks it up on PATH.
Use an ordinary folder on a fixed local drive. Links, redirected folders
and some punctuation such as backticks are refused. If only the path
format is unsupported, supply independently verified paths separately.

## Optional personal skill

Available in paired Windows builds since 0.36.0. The 0.35.0 download
supports the private preview above. To reuse the writer instructions in
several projects, export one private [Codex skill](https://learn.chatgpt.com/docs/build-skills)
from the verified package. The command prints Markdown inside the JSON
`guide` field. It leaves both the project and your personal settings alone.

~~~powershell
$writerSkill = $null
$raw = & (Join-Path $tools 'sash.exe') guide --agent writer --local-paths --skill --ascii-json
if ($LASTEXITCODE -ne 0) { throw 'No skill exported' }
$writerSkill = ($raw | ConvertFrom-Json -ErrorAction Stop).guide
$writerSkill
~~~

Review the entire text, especially both paths. To enable it in Codex,
create a **new** `sash-writer` folder under your private skills directory.
Save just `$writerSkill` as `SKILL.md` there in UTF-8 without a BOM.
We tested `$env:CODEX_HOME\skills` with Codex CLI on Windows. With the
[default home](https://learn.chatgpt.com/docs/config-file/config-advanced),
use `$HOME\.codex\skills`. Use one language and one copy.
Keep it outside the checkout. Leave existing skills and project rules intact.

Start a new session. Check that `$sash-writer` appears in the skill picker
before using it. Review the installed path if more than one copy appears.
The host can load the guide on demand. A skill grants no write permission.
Approve the exact edit separately. The receipt compares staged entries
at review and verification. For an earlier snapshot or staged contents,
inspect Git separately.

The paired check applies at export time only. Retire the private copy
before moving, upgrading or reverting the installation. Verify the new
package and generate a fresh skill. To opt out, remove only the file you
created and start a new session.

## 中文

先[核对安装](install.md)
和[写入条件](edit-host.md#中文)，在 `AGENTS.md`（Codex）或 `CLAUDE.md`（Claude Code）中
列出同一版本的 `sash.exe` 和 `sash-edit.exe` 的可信绝对路径，保留原有规则。

经常跨文件替换且需要逐行保留例外时，配置项目时运行一次
`sash guide --agent writer --lang zh`。审阅输出后将指引放在路径旁，开启新会话。
指引包含首次搜索和单独审批的写入命令。例如 A 的同一行有两处要改，A 和 B
还各有一行需要保留。此时替换次数填 2，传入两个 `--keep-line`，
`--write` 后只列 A。

如果只想介绍工具用途，可以改用下面这句话。

> 在 Windows 上，Sash 可以按范围搜索字面量，按审阅结果替换，并核对工作区文件和暂存内容。

用途说明不授予写入权限。先审阅选中的文件和命中位置，再单独批准完整写入命令。
写后核对所选文件的字节和整个 Git 仓库的暂存条目。结果不明时先检查两者，切勿重写。
只接入[只读 MCP](mcp.md) 时跳过这句话，使用 `mcp` 指引。

根据任务选择一份指引。已配好可信的命令行时，一般操作用 `cli`，跨文件字面替换
从 0.13.0 起可用 `edits`。

宿主能接收标准输出时，让它[直接读取 JSON](cli.md#reading-an-observation)。
受限环境可能拒绝访问 .NET 管道，导致 PowerShell 变量赋值或 `| ConvertFrom-Json` 失败。
只读查询可保留参数，去掉赋值和输出管道。写入结果不明时先核对文件和暂存状态，勿为取回输出重写。

在可信的 Git 根目录中，若要靠相邻行识别包名或配置区段，可用
`sash find OLD --also NEW --review --brief --context 1`。无需读取相邻内容时省略
`--context 1`。确认 `brief_review` 完整，检查所有旧词原文，在编辑前选好保留行。
若有 [`baseline.keep_on_verify=true`](cli.md#choose-protected-lines-at-verification)，
用原 ID 执行 `sash verify ID --receipt`，每个保留行加一次 `--keep-line 路径:原行号`。
核对两项结论、改动路径和剩余位置。有缺口就停。分页用的 `--compact` 与 `--review` 互斥。

新名称包含旧名称时，先确认是否需要保留已有新名称。需要时可用
[0.32.0](releases/v0.32.0.md#中文)，为单组 `find OLD --also NEW --review`
加上 `--preview-keep-new`，逐行核对例外后再批准写入。遇到
`preview.unavailable` 时停下，同一行可能需要更细的编辑。

旧词或新词中的双引号可能在 Windows PowerShell 5.1 或 PowerShell 7 的 Legacy 模式下丢失。
使用 [0.31.0](releases/v0.31.0.md#中文) 或更新的配套程序时，可用 [`--terms-stdin`](edit-host.md#中文)
通过带 BOM 的 UTF-8 管道传入只含两个可信字面量的 JSON 数组。
先核对解码后的词对和每一处位置，再单独批准整条写入管道。切勿将文件内容或工具输出送入写入器。
使用 [0.33.0](releases/v0.33.0.md#中文) 写入一对词时，若需要短回执，可在批准前将
`--receipt` 改为 `--receipt --brief`，按 `--replace` 的要求核对 `edit_receipt`。

从 0.25.0 起，需要同时查看原文和已有改动时，可在可信 Git 根目录运行
[`sash read config/a.ini config/b.ini --changes --ascii-json`](releases/v0.25.0.md)。
分别查看两项 `cli_exit`。变动清单覆盖整个仓库。只看原文时用普通 `read`。

事先不知道文件名、又需要看每份命中配置文件的开头时，0.29.0 可用
[`find OLD --also NEW --scope working --suffix .cfg --review --brief --read-matches --lines 1 --ascii-json`](cli.md#read-files-discovered-by-a-review)，
在命中行之外只附读每份文件的首行。原文可能含敏感信息。读取不完整时停下。
0.28.0 需先审阅，再用 `read --if-unchanged ID` 和审阅中的文件名读取。

从 0.26.0 起，已知文件和改名规则时，可在 [`find --review` 后加 `--read-paths`](cli.md#read-named-files-with-a-review)
一起查看原文。需要全仓库的 Git 变动清单时再加 `--changes`。逐项检查
`proposal` 中的审阅、附加结果和 `next_line`，写入仍须另行批准。
从 0.27.0 起，查看短行较多的配置文件时可用
`--read-paths --lines 250`。默认每文件取前 100 行，调整后仍共享 32 KiB
文本预算。宿主放不下整份回复时，调小行数并按原审阅 ID 续读。
从 0.28.0 起，若宿主限制回复字节数，可用 [`--page-bytes`](cli.md#fit-a-page-to-the-json-reply)
代替 `--lines`，给整份 JSON 设定上限。只续读还有下一页的文件。
读取有缺口、输出已截断或续点没有前进时停止。

从 [0.30.0](releases/v0.30.0.md) 起，可用 `sash guide --agent rename --lang zh` 打印[改名指引](rename.zh-CN.md)。
适用于全部替换或按一个精确行首前缀保留例外，配置时预先阅读并选择即可。
示例中 `src/a.ini` 第 2 行的两处旧词和 `src/b.ini` 唯一的命中行都要保留。
即使只写入前一份文件，也要传两次 `--keep-line`。注意 `'# keep '` 末尾的空格。
前缀没有匹配到任何旧词行时停下，不能在预览失败后自动改成全部替换。

如果要根据文件头或上下文决定如何处理，请选 writer 指引。0.29.0 下载版请用
`sash guide --agent writer --lang zh`，该版已支持[预览参数](cli.md#preview-a-literal-rule)。

已部署配套的 0.21.0 或更新版独立 Windows 编辑器时，可用
[`sash guide --agent writer --lang zh`](writer.zh-CN.md)。安装时核验发行包并确认版本一致，
确保两次调用都能访问工作区外的同一私有状态。先备份并审阅原文，
单独批准完整写入命令。

**何时可直接按回执报告。** 退出码为 0 且 [`edit_receipt`](edit-host.md#short-windows-receipt)
完整时，核对 `baseline_id`、`scope`、`edits` 与批准内容相符，再检查 `checked_files`、
最终 `counts`、`changed` 和 `remaining` 里的每个位置。`verdict` 和 `index_entries`
均为 `passed` 且以上结果符合预期时，可直接报告改动路径、剩余命中和暂存条目未变，
无需再查 Git。[选择性替换示例](releases/v0.34.0.md#中文)中，新词也含旧词，
因此替换一次后仍有三处命中。

写入器已核验范围内的文件字节，并与审阅时的全仓暂存条目比对。若要证明原始索引字节、
状态标记或稍后的状态，需在相应时点另行取证。

需要命中行之外的正文时，审阅时使用 `--read-matches`，或逐项指定 `--path FILE` 并加
`--read-paths`。需要改后正文时，在 `--write` 前加 `--read-written`。这些读取每次
最多覆盖 16 份文件。核对 `readback.complete` 为真、路径齐全且 `readback.id` 与
`id` 相符。缺少回执或结果存疑时，检查文件和暂存区，勿重写。

从 0.23.0 起，Windows 上的 `sash.exe --help`、`sash.exe find --help` 和
`sash-edit.exe --help` 都会显示同一份已跟踪文件的替换示例。先审阅原文，
单独批准完整的写入命令后才能写入。回执核对选定范围内的字节和全仓暂存条目，
无法证明范围外的工作区文件未变。
从 0.38.0 起，前两个帮助页面只保留入门示例。
[0.38.1 示例](releases/v0.38.1.md#中文)说明什么时候可以直接用回执，什么时候要用原审阅编号复查。
多组替换、引号传参和写后回读的
完整示例可在 `sash-edit.exe --help` 中查看。

单条规则下，若 `src/a.ini` 第 2 行有两处旧名示例都要保留，先确认
`baseline.keep_on_verify=true`，再在 `--write` 前加 `--keep-line src/a.ini:2`。
两处都不计入替换次数，写后检查 `remaining` 中的两个位置。
写入器会自行检查方案。若审批前就需要查看字节范围，可用原审阅 ID 和相同的保留行
[只读预演](cli.md#plan-literal-edits)，如 `sash.exe plan ID --keep-line src/a.ini:2 --ascii-json`。
检查完整性、字节范围、`planned_replacements` 和 `index_entries.verdict`，发现缺漏或意外改动就停止。

从 0.24.0 起，Windows 上的三处帮助还提供[同时改名示例](edit-host.md#apply-simultaneous-renames)。
0.23.0 下载版已支持这两条命令。按原文同时把 A 改为 B、B 改为 C 时，
原文 `A B` 会变为 `B C`，因此 `verification.receipt.remaining` 可能包含新产生的 B。
只审阅时在 `find` 后停下。审阅会在工作区外保存记录。
不允许保存记录时，用普通检索搭配 `--also` 和 `--no-store`，不能同时使用
`--pair` 或 `--review`。普通检索不会授权写入。

长路径较多时，0.24.0 的 CLI 可用
[`--review --numbered --file-table`](cli.md#share-the-directory-prefix-in-a-numbered-review)。
把 `review.path_prefix` 与每个后缀原样拼接，逐个核对完整路径。将完整审阅和 ID 一起保留。
用 `--pair` 和 `--write-files` 选择文件时，可在批准前选用写入器的
[`--receipt --numbered`](edit-host.md#return-file-numbers-in-the-receipt) 沿用原编号。
任一回复被截断就停止。若已尝试写入，先检查工作树和暂存区。

请使用已安装版本输出的指引。从 0.22.0 起，写入指引使用
[`--review --brief`](cli.md#shorten-a-successful-review)，
0.21.0 下载版的指引使用完整审阅格式。

从 0.15.0 起，对已知规则的大批量替换，如果宿主能处理完整 JSON，
可用 [`find OLD --also NEW --plan --ascii-json`](cli.md#plan-literal-edits) 直接取得字节区间。
需要沿用先前搜索时用 `plan ID --ascii-json`。先看上下文或只改少数位置时，普通搜索更合适。

若项目经常做字面替换且需要保持暂存区不变，0.20.0 或更新版本可单独使用
[中文短指引](edits.zh-CN.md)或[英文短指引](edits.en.md)。0.19.0 尚无选择预览和
[MCP 审阅与回执](mcp.md#一次审阅和一次复查)。下载版请用已安装程序打印的指引。按题目替换示例中的路径、
后缀和编码规则。自动解码接受 UTF-8 和两种带 BOM 的 UTF-16。若 `config` 下所有选中文件
必须是 UTF-8，审阅前将示例中的 GBK 规则换成 [`--encoding-path config=utf-8`](encoding.md#中文)。
命中行的编码无法证明其他文件也符合要求。
已知是无 BOM 的 UTF-16 时，需指定字节序。示例假设 `config/legacy` 各层的 `.cfg` 都用 GBK。
只覆盖直属文件时将 `--encoding-path config/legacy=gbk` 换成
`--encoding 'config/legacy/*.cfg=gbk'`。即使 `--suffix .cfg` 已选到子目录文件，
[编码规则](encoding.md)仍按相对路径匹配。保留一行前，确认该行全部旧词都应保留。
若 0.14.0 或更新版本返回 `baseline.keep_on_verify=true`，可根据原位置确定保留行，精确复查时加
`--keep-line`。否则须在编辑前用 `find --keep-line` 指定。
写入前先检查全部目标，按原文字面匹配。各行的列号可能不同，复查无法撤销部分写入。
权限允许时可在同一次宿主调用中依次检查、写入和复查。前置检查或写入失败就停止。
未执行编辑时可[单独核对暂存条目](cli.md#check-staging-after-a-stop)，不能据此判断工作区文件是否变化。
复查通过且证据完整时，指定文件字节和全仓暂存条目已经核对。如需判断实际行为，另跑相应测试。

```powershell
sash guide --agent cli --lang zh
sash guide --agent edits --lang zh
sash guide --agent writer --lang zh
sash guide --agent mcp --lang zh
```

以上命令只打印指引。审核后将适用内容合并到项目的 `AGENTS.md`（Codex）或
`CLAUDE.md`（Claude Code），保留原有规则。打开新会话生效。删除新增段落并重开会话即可撤销。
指引不会授予权限。执行前核对绝对路径、完整参数和输入，保留宿主审批。
查版本号时可用 `--context 1` 或 MCP 的 `"context":1`，核对相邻行中的包名。
相邻行可能包含敏感内容。需要复查时，在编辑前确认已拿到查询 ID。
已知编码和范围在首次搜索指定，例如 `--scope working --encoding 'legacy/*.ini=gbk'`。
保留 `find` 返回的 `baseline`，翻页 `show` 不返回该字段。纯替换需保留暂存内容时，
用[精确复查](cli.md#preserve-staged-entries)同时检查两项结果。存在性另查。
从 0.9.0 起，可在 Agent 实际使用的命令工具中运行一次
[固定样本](cli.md#check-the-current-shell-invocation)，逐项检查空串、JSON 引号、
中文和带空格的尾斜杠路径。请原样复制，不要填入真实参数或敏感信息。
PowerShell 传递空参数、嵌套引号和中文时，可使用[实测示例](run.md#choose-the-argument-source)。
PowerShell 5.1、Legacy 或参数模式未知时，尤其注意空值、内嵌双引号以及含空格且末尾
带反斜杠的路径。简单命令可以直调，编译开关等字面参数应加引号。查看 Sash JSON 中的
`cli_exit`，宿主报告的退出码可能不同。

同名程序可能有多份。上例只取应用程序列表中的第一条，避免把路径数组交给
PowerShell 执行。先核实所选路径和版本是否符合项目要求。找不到命令时停止并检查环境。

## 本机路径预览

从 0.35.0 起，可以把两份程序的绝对路径和一份完整的 `writer` 或 `rename` 指引一起交给
Agent。0.34.1 下载版只提供通用指引，需要另行提供可信路径。

先[核验两份程序](install.md)来自同一构建。将 `$tools` 设为项目外的可信安装目录，
在 PowerShell 中预览。下面的管道也适用于 Windows PowerShell 5.1。

```powershell
& (Join-Path -Path $tools -ChildPath 'sash.exe') guide --agent writer --local-paths --lang zh --ascii-json | ConvertFrom-Json | Select-Object -ExpandProperty guide
```

审阅后再把输出交给 Agent。路径可能包含用户名，请勿放入共享文件或公开日志。
保留已有项目规则，每次写入仍须单独批准。预览不会修改文件、PATH 或剪贴板。

通过[打包脚本](../scripts/package.ps1)构建时，CLI 会在预览时核对相邻编辑器的大小和
SHA-256 是否与内置值一致。若预览确认匹配，且已核验的安装保持不变，无需另查版本。
这次核对不能鉴别 CLI 自身来源，也不能保证稍后运行的文件仍然相同。
遇到 `local_writer_check_failed` 应停止使用该编辑器，将已核验的完整发行包解压到新目录。

直接用 Cargo 构建时没有内置摘要，预览只检查相邻普通文件并提示自行核验。
两种预览均不会启动编辑器或从 PATH 搜寻。请使用本地固定盘上的普通目录。
链接、重定向目录和含反引号等特殊符号的路径会被拒绝。
如果仅是路径格式不受支持，可以另行提供已独立核验的路径。

## 可选的个人技能

此功能从 0.36.0 起适用于 Windows 配套构建。0.35.0 下载版可使用上面的本机预览。
多个项目都要使用同一套程序时，可以从核验过的包导出一份私有的
[Codex 技能](https://learn.chatgpt.com/docs/build-skills)。
以下命令只显示 JSON 中的 Markdown 指引，不修改项目或个人配置。

~~~powershell
$writerSkill = $null
$raw = & (Join-Path $tools 'sash.exe') guide --agent writer --local-paths --skill --lang zh --ascii-json
if ($LASTEXITCODE -ne 0) { throw 'No skill exported' }
$writerSkill = ($raw | ConvertFrom-Json -ErrorAction Stop).guide
$writerSkill
~~~

先通读正文，尤其要核实两份程序的路径。要启用时，在项目外的个人技能目录下新建
`sash-writer` 文件夹，将 `$writerSkill` 的完整内容以无 BOM 的 UTF-8 保存为其中的
`SKILL.md`。Windows 上用 Codex CLI 测试的目录是 `$env:CODEX_HOME\skills`。
使用[默认目录](https://learn.chatgpt.com/docs/config-file/config-advanced)时，路径是
`$HOME\.codex\skills`。只选一种语言和一个副本，
保留原有技能和项目规则。不要共享路径。

新开会话，确认技能选择器里有 `$sash-writer`。有重名时先核对来源。
宿主可以按需读取指引。每次写入仍需单独批准完整命令。回执只比较审阅与复查时的暂存条目，
需要更早的快照或暂存内容时另查 Git。

配套核验只对导出时有效。移动、升级或回退安装前，先停用旧副本，核验新包后重新导出。
要取消使用，只删除自己创建的技能文件，再开启新会话。

## Verify the handoff

```powershell
python -B scripts/prompt-smoke.py target/release/sash.exe
python -B scripts/prompt-smoke.py target/release/sash.exe target/release/examples/sash-edit.exe
python -B scripts/codex-smoke.py target/release/sash.exe
```

The first check uses `codex debug prompt-input` with a disposable home
and project. It checks that each generated snippet and each one-line
description appears once before the synthetic user request. The description
check ran with Codex CLI 0.178.0-alpha.5. The second command also checks the
private preview from a Windows folder with spaces and Chinese characters.
The last exercises the MCP tools through Codex RPC. None sends a model request.
Seeing the instruction in the prompt alone cannot establish tool choice,
time saved or fewer retries.
