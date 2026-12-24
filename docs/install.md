# Sash 1.0 for Windows x64 · 安装与卸载

## Scoop

With [Scoop](https://scoop.sh/) and Git installed, add the Sash repository once as a bucket.
Scoop checks the [manifest's SHA-256](https://github.com/Fanglei-Liu/Sash/blob/main/bucket/sash.json)
against the same unsigned ZIP used for manual installation.

已安装 [Scoop](https://scoop.sh/) 和 Git 的用户可以将 Sash 仓库添加为软件源，只需添加一次。
Scoop 从同一发行页下载未签名的 ZIP，并按[安装清单](https://github.com/Fanglei-Liu/Sash/blob/main/bucket/sash.json)校验 SHA-256。

```powershell
scoop bucket add sash https://github.com/Fanglei-Liu/Sash
scoop install sash/sash
sash --version
```

For everyday use, run `sash` directly. The optional writer check rejects directory junctions,
including Scoop's `current`. For 1.0.0, run the check from the version directory below.
Keep the output private because it contains local paths.

日常命令直接用 `sash`。核验配套编辑器时，Sash 会拒绝经过目录联接的路径，包括 Scoop 的
`current`。下例直接使用 1.0.0 的实际目录。输出包含本机路径，请勿公开。

```powershell
$tools = Join-Path (Split-Path -Parent (scoop prefix sash)) '1.0.0'
& "$tools\sash.exe" guide --agent writer --local-paths --lang en --ascii-json
```

Run `scoop update sash` when a new version is available. Check the version directory again after upgrading.
To uninstall, run `scoop uninstall sash`. To remove the bucket too, run `scoop bucket rm sash`.

有新版本时，用 `scoop update sash` 升级，升级后请重新确认实际版本目录。
用 `scoop uninstall sash` 卸载程序。如需一并移除软件源，再运行 `scoop bucket rm sash`。

## ZIP

Download the ZIP and `SHA256SUMS` from the [same release](https://github.com/Fanglei-Liu/Sash/releases/tag/v1.0.0).
The executables are unsigned. Use a clean, trusted download directory outside
your projects. If you have GitHub CLI, also verify the build origin before
extracting with `gh attestation verify sash-1.0.0-windows-x86_64.zip --repo Fanglei-Liu/Sash`.
Stop if verification fails.

从[同一版本](https://github.com/Fanglei-Liu/Sash/releases/tag/v1.0.0)下载 ZIP 和 `SHA256SUMS`。
程序尚未做 Windows 代码签名。请在项目外新建可信下载目录。
如有 GitHub CLI，解压前也用上方命令核验构建来源。核验失败时停下。

```powershell
$zip = 'sash-1.0.0-windows-x86_64.zip'
$lines = @(Get-Content -LiteralPath .\SHA256SUMS -ErrorAction Stop | Where-Object { $_.EndsWith("  $zip") })
if ($lines.Count -ne 1 -or $lines[0] -cnotmatch '^[0-9a-fA-F]{64}  [^ ]+$') { throw 'Expected one checksum for this ZIP' }
$hash = (Get-FileHash -Algorithm SHA256 -LiteralPath $zip -ErrorAction Stop).Hash
if ($hash -ne $lines[0].Substring(0,64)) { throw 'Checksum mismatch' }
if (Test-Path -LiteralPath .\Sash-1.0.0) { throw 'Choose a fresh directory' }
Expand-Archive -LiteralPath $zip -DestinationPath .\Sash-1.0.0 -ErrorAction Stop
$tools = (Resolve-Path -LiteralPath .\Sash-1.0.0 -ErrorAction Stop).Path
$reported = & "$tools\sash.exe" --version
if ($LASTEXITCODE -ne 0 -or $reported -cne 'sash 1.0.0') { throw 'Check the CLI version' }
$pair = & "$tools\sash.exe" guide --agent writer --local-paths --lang en --ascii-json | ConvertFrom-Json -ErrorAction Stop
if ($LASTEXITCODE -ne 0 -or $pair.cli_exit -ne 0 -or $pair.guide -cnotlike '*SHA-256*Sash 1.0.0*') { throw 'Check the paired writer' }
$env:Path = "$tools;$env:Path"
& "$tools\sash.exe" doctor --lang zh
```

[Check argument handling and read the saved output](releases/v1.0.0.md#try-the-argument-check)
with the same `$tools` variable. [用同一安装目录试传复杂参数并找回输出](releases/v1.0.0.md#中文)。

The CLI checks the adjacent writer without starting it. Keep `$pair` private
because it includes local paths. This changes PATH in the current shell only.
For a non-UTF-8 pipe into
`ConvertFrom-Json`, use [`--ascii-json`](cli.md#reading-an-observation).
It leaves the shell configuration alone. Check `Get-Command sash` if an alias wins.
Git scopes use [Git on PATH or an explicit executable](cli.md#select-a-git-executable). Directory scans need no Git installation.
Fixed-commit searches require Git 2.45 or newer.
Check the [host's Git context](cli.md#check-the-git-context) before using
Git scopes. The 0.33.0 package ignores a redirected index or checkout.

核对相邻编辑器时不会启动它。`$pair` 含本机路径，请勿公开。
上述 PATH 只在当前会话生效。若 PowerShell 管道按非 UTF-8 编码读回 JSON，
可直接用 `sash read '文档.txt' --ascii-json | ConvertFrom-Json`，无需修改终端配置。
这只保护 JSON 回传，传给子进程的参数仍需单独核对。Git 范围默认使用 PATH 中的 Git，也可[指定程序](cli.md#select-a-git-executable)。
固定提交搜索需要 Git 2.45 或更高版本。
使用 Git 范围前请[确认宿主环境](cli.md#check-the-git-context)。0.33.0 会忽略
通过环境变量指定的临时索引或其他工作区。

Extract into a trusted directory outside any projects. The CLI should
report `1.0.0`. Use absolute paths including the file extension.
The [Windows writer](edit-host.md#short-windows-receipt) is optional.
It can write files without Python or Node. Run `sash.exe guide --agent writer`
for a review and approval example. Keep Git, the private state and the
two executables fixed across both calls. Use the [private preview](agents.md#private-windows-preview)
before giving the paths to an agent. In the 1.0.0 package, this compares
the adjacent writer with the SHA-256 built into the CLI without running it.
Stop if the writer check fails. Keep the initial ZIP verification.
The optional `sash-edit.py`
requires isolated Python 3.9+. Choose one editor before approval. Back
up all current files and use a quiet checkout. Inspect any failure or
missing reply. Never retry with the other editor.

Unattended writing is not enabled. Applications using Node.js 20+ can
load `review/session.cjs` by trusted absolute path and supply their own
[approval callbacks](../examples/review/README.md#use-the-windows-writer).
There is no npm installation. Neither editor is started by a search or MCP.

解压到项目之外的可信目录。CLI 应显示 `1.0.0`。使用包含扩展名的绝对路径。
可选的 [Windows 编辑器](edit-host.md#中文)会实际写入，直接调用无需 Python 或 Node。
先用 `sash.exe guide --agent writer --lang zh` 查看审阅和审批步骤。
把路径交给 Agent 前，先[一起预览两份程序的路径和操作指引](agents.md#本机路径预览)。
1.0.0 发行包在预览时按 CLI 内置的 SHA-256 核对相邻编辑器，不会启动它。
仍须先核验 ZIP。版本号相同不能证明构建一致。编辑器核对失败时停止使用。
两次调用沿用同一套程序、Git 和私有状态。原有 `sash-edit.py` 需要隔离的 Python 3.9+。
先备份所有当前内容、停止其他写入者，选定一个编辑器并单独批准完整命令。
失败或没有收到回复时核查现场，不得换用另一个编辑器重试。

压缩包不会开启自动写入。使用 Node.js 20+ 的应用可按可信绝对路径加载
`review/session.cjs`，自行接入[审批回调](../examples/review/README.zh-CN.md#在-windows-会话中使用原生编辑器)。
无需安装 npm 包。搜索和 MCP 都不会启动编辑器。

The [native review](cli.md#review-all-old-lines-together) is part of
`sash.exe`. Point the agent at its trusted absolute path. Reuse the
same installation across projects, keeping result state private.

[原生审阅](cli.md#review-all-old-lines-together)已包含在 `sash.exe` 中。
建议让 Agent 使用可信的绝对路径。不同项目可复用同一份程序，各自保管结果。

When the host starts each command in a separate sandbox, check that
both commands can access the same private state directory. A temporary
directory may change between invocations. For a new integration, test
`find` and `show ID` across calls on a disposable project before editing.
If you set `SASH_STATE_DIR`, use the same authorized absolute path outside
the workspace for both calls. Saved excerpts are plaintext. If a result
is missing after an edit, recover the original evidence or compare with
an independent baseline. Never repeat the write to obtain another ID.

宿主为每条命令启动独立沙箱时，临时目录可能每次不同。首次接入时先用临时项目分两次
调用 `find` 和 `show ID`，确认能读取同一份记录。若指定 `SASH_STATE_DIR`，
各次调用应使用工作区外同一处已获授权的私有绝对路径。记录含明文片段。
写后找不到原记录时，先恢复原证据或用独立基线核对，不要为获得新 ID 重复写入。

## Upgrade, rollback and removal · 升级、回退与清理

For 1.0.0 and 0.38.1, use the same commands. Keep the installations separate.
The [1.0.0 download checks](../evals/trials/protocol.md#windows-100-receipt) include the SHA-256 of both programs.
The [0.38.1 checks](../evals/trials/protocol.md#windows-0381-receipt) apply only to that earlier download.

1.0.0 和 0.38.1 的命令相同，安装目录请分开保留。
[1.0.0 下载验证记录](../evals/trials/protocol.md#windows-100-receipt)列出两个程序的 SHA-256。
[0.38.1 下载验证记录](../evals/trials/protocol.md#windows-0381-receipt)仅适用于旧版下载件。

Keep versioned directories side by side and point a new terminal at the
preferred version. Switch both executables and the optional `review/`
modules together. Start a fresh review for a new edit.
Before changing or removing an installation, retire its [personal skill](agents.md#optional-personal-skill).
The exported paths stay fixed. Verify the new package before generating
another copy. On 0.35.0 omit `--skill` and use the private preview directly.

The [0.35.0 private preview](releases/v0.35.0.md) contains absolute paths.
Discard it when switching installations. On 0.34.1, omit `--local-paths`
and provide the verified paths separately. Never retry an uncertain write.

The [0.34.1 review](releases/v0.34.1.md) can include `text_check`.
The 0.34.0 paired Node.js host can reject this field. To roll back,
switch the whole package. Keep the explicit encoding rules even when
the older review omits the summary.
The [rollback check](../evals/trials/protocol.md#windows-0341-receipt)
verified the same edit with each complete package in a fresh checkout.

In [0.34.0](releases/v0.34.0.md), keep the original ID and the exact
exceptions with the approval. Repeat temporary choices on each check.
The 0.33.2 writer lacks `--keep-file` and `--keep-hit`. A file choice can
be expanded into its approved original lines. A single match on a mixed
line cannot be represented by a line exception. Finish that check with
the original version. Never drop exceptions when switching tools.
The [0.34.0 rollback check](../evals/trials/protocol.md#windows-0340-receipt)
confirmed that 0.33.2 rejects both new options before writing.
On 0.33.1, automatic decoding can accept UTF-16 files outside the hit
rows without a warning. Keep [explicit UTF-8 rules](encoding.md#require-utf-8)
when the whole selection must be UTF-8.
In the [0.33.2 download check](../evals/trials/protocol.md#windows-0332-receipt),
the explicit rule kept the known UTF-8 hit and flagged the unread file
on both Windows PowerShell 5.1 and PowerShell 7.

On 0.33.0, check for a redirected Git context before trusting an older
review. Its absence of a warning cannot confirm which index the host uses.
For a write with an uncertain outcome, inspect the files and the intended
index directly. Never repeat the write to recover a reply.
In the [download check](../evals/trials/protocol.md#windows-0331-receipt),
0.33.1 stopped when the host redirected the index after review.
With the default index, fresh edits passed on 0.33.1, 0.33.0 and
0.33.1 in separate checkouts.

On 0.32.0, the [quoted edit](releases/v0.33.0.md) uses the full report.
For a new task, start a new review with that version. Omit `--brief` on
the **writer** and keep `--receipt`. The search still accepts `--brief`.
Check `verification.id`, the verified paths and the staged-entry verdict.
A search issue may lack its UTF-8 byte offset. Inspect the affected file
before continuing. Never repeat a write during rollback.
In [three separate test checkouts](../evals/trials/protocol.md#windows-0330-receipt),
0.32.0 rejected the new writer flag. Its full report and the 0.33.0 short
receipt covered identical edits after fresh reviews.

On 0.31.0, omit [`--preview-keep-new`](releases/v0.32.0.md). Start a
fresh `find OLD --also NEW --review` with the original scope. Inspect
each line, including existing NEW matches. Specify each approved
whole-line exception with `--keep-line` and get new approval for the count,
paths and command. Stop if only part of a line should change. Always
use `--review` with preview flags. A successful exit on 0.31.0 can
hide an ignored flag. A failed UTF-8 read lacks the byte offset.
In the [rollback check](../evals/trials/protocol.md#windows-0320-receipt)
the old prefix alone would have suggested four edits. Only two were
authorized. Both versions made those two edits and preserved staging.

On 0.30.0, neither program accepts [`--terms-stdin`](releases/v0.31.0.md).
For quoted terms, use 0.31.0 or later, or use a trusted host that preserves
both literals as arguments. Start a fresh `find OLD --also NEW --review`
with the intended scope. Check both strings and all locations, then
obtain new approval for the exact writer command. Stop if the host
changes either string.
In the [rollback check](../evals/trials/protocol.md#windows-0310-receipt)
the count alone could match the wrong file. The quoted key had to be
at line 2, column 4 of `keys.json`.

On 0.29.0, use `sash.exe guide --agent writer` in place of
`guide --agent rename`. Review any project instructions copied from
[0.30.0](releases/v0.30.0.md). The preview flags already work on
0.29.0. Start a fresh review and get new approval for any new write.
In the [rollback check](../evals/trials/protocol.md#windows-0300-receipt)
both versions planned the same two changes and kept three matches.

On 0.28.0, omit `--read-matches` and any page options from the review.
Start a new review. Use its `proposal.id` with `read --if-unchanged ID`
on the discovered source paths, up to 16 per call. Apply the page options
to [that read](releases/v0.29.0.md). The [rollback check](../evals/trials/protocol.md#windows-0290-receipt)
returned the same headers and digests on both versions. After the first
line changed, neither version returned the next line from that file.

On 0.27.0, replace `--page-bytes` and its value with a fixed line count
such as `--lines 100`. Start a new review and check the size of each reply.
Follow [the remaining lines](releases/v0.28.0.md) with the new review's
`proposal.id` and the returned `next_line`. Stop if a page is clipped.
In the [rollback check](../evals/trials/protocol.md#windows-0280-receipt),
0.27.0 rejected the byte limit with exit 3. Two 100-line pages recovered
the same text. Both versions refused the next page after line 1 changed.

On 0.26.0, omit `--lines` from `find --review --read-paths`. Follow
`next_line` using `read --if-unchanged` with `proposal.id`. Leave
`--read-written` out of a **new** writer command and obtain separate
approval. After a successful edit, [read the result](releases/v0.27.0.md)
using the verification ID from the receipt. Never repeat a write for text.
In the [rollback check](../evals/trials/protocol.md#windows-0270-receipt),
these extra reads returned the same UTF-8 and UTF-16LE text. Both
versions refused to return the edited files using the old review ID.

On 0.25.0, split the [combined review](releases/v0.26.0.md) into two calls.
Run the review without `--read-paths` or `--changes`, check its top-level
`id`, then use that ID with `read --if-unchanged` on the same files.
Add `--changes` to `read` only when you need the Git inventory. Check both
replies and every `next_line` before proposing an edit.
The [rollback check](../evals/trials/protocol.md#windows-0260-receipt)
confirmed that `find` rejects either extra flag with exit 3 on 0.25.0.
The two calls recovered the same text and Git inventory.

On 0.24.0, `read --changes` exits with code 3. To get the results of
[the combined read](releases/v0.25.0.md), run
`sash read config/a.ini config/b.ini --ascii-json` and
`sash changes --ascii-json` at the trusted checkout root. Check both
exit codes. In the [0.25.0 rollback check](../evals/trials/protocol.md#windows-0250-receipt),
the file contents remained available even when a damaged index caused
the Git check to fail. Neither approach provides an atomic snapshot.

If you switch back to 0.23.0, `find` rejects `--file-table` with exit 3
before creating a review. For a new batch, keep `--review --numbered`
and omit [`--file-table`](cli.md#share-the-directory-prefix-in-a-numbered-review).
Use a path-based receipt. The Windows writer's
[numbered receipt](edit-host.md#return-file-numbers-in-the-receipt)
requires 0.24.0 or later.

For an existing ID, try `show ID` in the original workspace with the
original private state directory. In the [rollback check](../evals/trials/protocol.md#windows-0240-receipt),
0.23.0 could read and verify saved single-rule and multi-rule reviews
created with `--file-table` in 0.24.0. If a write may have started,
inspect the files and index. Never repeat it after switching versions.

When 0.22.0 opens a numbered multi-rule review from 0.23.0, `show` and
`verify` exit with code 3 and report `invalid_result`. Try the same ID in
0.23.0 with the original workspace and state directory before assuming
the record is lost. Since 0.23.0 the Windows writer can briefly block
directory renames or removal during a verification pass.
Use a separate private state directory per version and keep the original
path with each ID.
Close that terminal to undo PATH changes. Delete the
extracted directory to uninstall. Stored plaintext excerpts live separately.
Review the [state paths](cli.md) before discarding them. No service is installed.

将新旧版本解压到不同目录，两个程序和可选的 `review/` 模块一起切换。
切换或卸载前先停用指向旧路径的[个人技能](agents.md#可选的个人技能)。
核验新安装后重新生成。回退至 0.35.0 时去掉 `--skill`，直接使用本机预览。

[0.35.0 本机预览](releases/v0.35.0.md#中文)含绝对路径。切换安装后弃用旧预览。
回退到 0.34.1 时去掉 `--local-paths`，另行提供已核验的路径。写入结果不明时切勿重试。

[0.34.1 审阅](releases/v0.34.1.md#中文)可附带 `text_check`。
0.34.0 的多项改名 Node.js 宿主可能拒绝该字段。回退时整包切换，
旧版没有这份统计，仍应保留显式编码规则。
[回退测试](../evals/trials/protocol.md#windows-0341-receipt)分别使用两个完整版本，
在各自独立的工作区验证了同一项修改。

新任务请用同版工具重新审阅。[0.34.0](releases/v0.34.0.md#中文) 的审批记录应包含原始编号和完整例外，
每次复查都需提供临时选择。0.33.2 写入器不支持 `--keep-file` 或 `--keep-hit`。
整份文件可按已批准的原始命中行逐行保留。混合行中的单处例外无法用整行表示，
应使用原版本完成复查。回退时切勿省略例外。
[0.34.0 回退测试](../evals/trials/protocol.md#windows-0340-receipt)确认，
0.33.2 会在写入前拒绝这两个新参数。
回退到 0.33.1 时，未命中旧词的文件即使被自动识别为 UTF-16，
也不会收到提醒。仅接受 UTF-8 时仍须[显式指定编码](encoding.md#中文)。
[0.33.2 下载版复查](../evals/trials/protocol.md#windows-0332-receipt)在 Windows PowerShell 5.1
和 PowerShell 7 上验证了显式规则，已知的 UTF-8 命中仍会显示，无法按要求读取的文件会单独列出。

回退到 0.33.0 时，先核对宿主使用的 Git 目录、
工作树和索引。旧版可能在没有警告时检查默认索引。写入结果不明确时先检查
文件和实际索引，不要为了获取回执重复写入。
[下载版实测](../evals/trials/protocol.md#windows-0331-receipt)中，审阅后改用临时
索引时，0.33.1 在写入前停止。使用默认索引时，依次用 0.33.1、0.33.0、0.33.1
在三个独立工作区重新审阅和修改，三次均通过。

回退到 0.32.0 时，新任务用该版本重新审阅。含双引号的改名使用[完整回执](releases/v0.33.0.md#中文)，
仅在写入命令中去掉 `--brief`，保留 `--receipt`。搜索仍可使用 `--brief`。
核对 `verification.id`、路径和暂存结果。搜索遇到非法 UTF-8 时可能没有字节偏移，
先检查原文件。不能为切换版本而重写。
[三份独立副本](../evals/trials/protocol.md#windows-0330-receipt)中，旧版拒绝了新写入参数。
在各自重新审阅的副本上，旧版完整报告和新版短回执对应的修改结果逐字节一致。

回退到 0.31.0 时，去掉 [`--preview-keep-new`](releases/v0.32.0.md#中文)，
按原范围重新运行 `find OLD --also NEW --review`，逐行检查已有的新词与其他命中。
每个整行例外都用 `--keep-line` 指定，重新审批次数、路径和完整命令。
遇到只应改一部分命中的行时停下。预览参数需要同用 `--review`，
0.31.0 可能忽略参数仍返回成功。该版本的 UTF-8 读取失败结果没有字节偏移。
[回退检查](../evals/trials/protocol.md#windows-0320-receipt)中，
只用原有前缀会建议改四处。两版都按批准的两处写入，保留了原始暂存内容。

回退到 0.30.0 时，两个程序都不接受 [`--terms-stdin`](releases/v0.31.0.md#中文)。
遇到带引号的词，请用 0.31.0 或更新版本，也可使用能原样传参的可信宿主。
用 `find OLD --also NEW --review` 指定原定范围重新审阅，
核对两个词和每一处位置，再单独批准新的完整写入命令。
传参有变化时停止。
[回退检查](../evals/trials/protocol.md#windows-0310-receipt)中，命中次数相同也可能找错文件。
带引号的旧键必须位于 `keys.json` 第 2 行第 4 列。

回退到 0.29.0 时，用
`sash.exe guide --agent writer --lang zh` 代替 `guide --agent rename`，
复核曾从 [0.30.0](releases/v0.30.0.md) 复制的项目指引。原有预览参数仍可用。
请重新审阅，每条新的写入命令都要单独批准。
[回退检查](../evals/trials/protocol.md#windows-0300-receipt)中，两版均计划改动两处，保留三处。

回退到 0.28.0 时，移除 `--read-matches`
和分页选项，重新审阅。用新的 `proposal.id` 和命中旧词的路径
[另行读取](releases/v0.29.0.md)，每组最多 16 份文件，分页选项加在
`read --if-unchanged ID` 上。[回退检查](../evals/trials/protocol.md#windows-0290-receipt)
中，两版返回了相同的首行和文件摘要。改动首行后，两版都拒绝续读该文件。

回退到 0.27.0 时，将 `--page-bytes` 和对应数值
改为固定行数，例如 `--lines 100`。重新审阅，用新的 `proposal.id` 和实际返回的
`next_line` [续读](releases/v0.28.0.md)。逐页检查回复大小，截断时停下。
[回退实测](../evals/trials/protocol.md#windows-0280-receipt)中，0.27.0 遇到字节参数
会以退出码 3 结束。改用两页、每页 100 行后，读到的原文与新版一致。
首行变化后，两版均拒绝续读。

回退到 0.26.0 时，给 `find --review --read-paths`
去掉 `--lines`，用 `proposal.id` 和 `next_line` 继续读取。新写入命令去掉
`--read-written` 并单独审批。成功后如需[查看结果](releases/v0.27.0.md)，
用回执里的核验编号读取，切勿为了取回原文重复写入。
[回退实测](../evals/trials/protocol.md#windows-0270-receipt)中，分开读取的 UTF-8 和
UTF-16LE 原文与新版一致。修改后再用旧审阅编号读取，两版均拒绝返回已变化的原文。

回退到 0.25.0 时，将[合并审阅](releases/v0.26.0.md)分两次执行。
先去掉 `--read-paths` 和 `--changes` 审阅，再用返回的顶层 `id` 执行
`read --if-unchanged` 读取原文件，需要 Git 清单才给 `read` 加 `--changes`。
逐项核对两个结果和所有 `next_line`，再决定是否申请写入。
[回退实测](../evals/trials/protocol.md#windows-0260-receipt)中，0.25.0 的 `find`
遇到任一新选项都会以退出码 3 结束。分开调用后，文件原文和 Git 清单均与新版一致。

回到 0.24.0 后，`read --changes` 会以退出码 3 结束。
在可信 Git 根目录将[组合命令](releases/v0.25.0.md)拆为
`sash read config/a.ini config/b.ini --ascii-json` 和 `sash changes --ascii-json`，
两次都要核对退出码。[0.25.0 回退检查](../evals/trials/protocol.md#windows-0250-receipt)中，
即使索引损坏导致 Git 查询失败，仍能拿到文件原文。新旧两种方式都无法保证同一时刻的快照。

回到 0.23.0 后，`find` 遇到 `--file-table`
会以退出码 3 结束，未创建新审阅。新批次保留 `--review --numbered`，
去掉 [`--file-table`](cli.md#share-the-directory-prefix-in-a-numbered-review)，使用带路径的回执。
Windows 写入器的[编号回执](edit-host.md#return-file-numbers-in-the-receipt)需要 0.24.0 或更新版本。

已有记录可在原工作区使用原私有状态目录，先运行 `show ID`。
[回退检查](../evals/trials/protocol.md#windows-0240-receipt)中，0.23.0 能读取并复查
0.24.0 使用 `--file-table` 保存的单规则和多规则审阅。
若写入可能已经开始，请检查工作树和暂存区，切换版本后也不能重写。

在 0.22.0 中用 `show` 或 `verify` 打开 0.23.0 的多规则编号审阅时，
会报告 `invalid_result`，退出码为 3。
先切回 0.23.0，在原工作区和原状态目录读取同一编号，再判断记录是否损坏。
从 0.23.0 起，Windows 写入器核验期间可能短暂阻止目录改名或移除。
建议各版本使用独立私有状态目录，记下每个编号对应的目录。
关闭终端即可撤销会话 PATH 变动。
删除解压目录可卸载。保存的查询和原文片段位于独立的[状态目录](cli.md)，请按需清理。

## From source · 源码构建

Use a stable Rust toolchain with a working native linker. Windows CI uses
x86_64 MSVC. Linux and macOS run the shared checks from source.
Use an explicit path to avoid a collision with a pre-existing `sash` utility.

```sh
cargo build --release --locked --bin sash
cargo test --locked
```

On Windows, append `--example sash-edit` to the build command for the
optional writer. Windows 上在构建命令末尾加 `--example sash-edit` 可同时构建独立编辑器。
