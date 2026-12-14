# Edit a reviewed selection

[中文](#中文) · [Host script](../scripts/sash-edit.py) · [Design](adr/0007-edit-host.md)

Use this optional **writer** for a mechanical literal edit after you know
which files and lines should change. Keep your usual editor for code
that needs judgment, concurrent workspaces, secrets or larger batches.
Sash itself supplies a read-only plan and the final check. MCP has no
write tool.

On Windows the [0.22.0 ZIP](install.md) includes a separate
[`sash-edit.exe`](#short-windows-receipt) alongside the Python script.
You can run the native program without Python or Node.js. Choose one
editor before approval. Neither editor is a fallback after a write.

## Before using the host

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

### Short Windows receipt

Check `sash.exe --version` and `sash-edit.exe --version` for a matching
build. Run `sash.exe guide --agent writer` to get a two-call example.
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

The [Node.js session](../examples/review/README.md#use-the-windows-writer)
accepts this executable as `nativeEditor` for either approval flow.
By default only protected OLD positions may remain. For an explicit
[single pass](../examples/review/README.md#replace-each-original-match-once),
the host predicts all remaining positions and checks them against the receipt.

### Approve numbered files on Windows

For long paths or filenames that are awkward to quote, use both executables
from the same 0.22.0 ZIP or build them together. Check for `--numbered` in `sash find --help`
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
are unchanged. Inspect all authorized paths and recover from your copy
before deciding what to do next.

Each batch is limited to 64 files, 8 MiB per source or result, 64 MiB of
projected data, the [plan limits](cli.md#plan-literal-edits) and OS
argument limits. Use ordinary local files with stable identities. Links,
reparse points, special files, duplicate identities, ambiguous paths and
editing `.gitignore` under `working` are refused. The host checks path
components and file handles, but cannot prevent a concurrent swap.
Python's strict codecs can reject GBK byte spellings accepted by Sash.
Use a compatible editor in that case.

## 中文

Windows 用户可用[同一份已核验的 0.22.0 压缩包](install.md)里的两个程序，
也可[从同一份源码构建](#windows-writer-from-source)。直接运行原生程序无需 Python 和 Node.js。
把程序和私有状态放在项目之外。先用 `sash.exe` 搜索并完成
下述审阅。单独批准 `sash-edit.exe` 的完整命令。分项指定词对、范围和次数时须加 `--receipt`。
它会原地写文件，计划和复查直接调用同一版本的库。仅用于支持文件身份查询的
本地固定盘，路径必须与实际长文件名完全一致。打开并检查目标时，
需要工作区根目录及各级父目录的列目录权限。权限不足时停止。最多另指定 128 条保留行。
由宿主设置超时，要求退出码为零、无诊断、完整 JSON 和通过核对的回执。
超时、异常或缺失回执都要先检查现场，不能换用脚本重试。
用两个程序各自的 `--version` 核对版本。运行 `sash.exe guide --agent writer --lang zh`
可查看两步示例。也可使用[原生简短回执](#short-windows-receipt)，参数与下方脚本的
`--replace` 相同。写入前选定一种命令并单独审批，两种写法不能先后执行。
在 [Node.js 会话](../examples/review/README.md#在-windows-会话中使用原生编辑器)中，
可通过 `nativeEditor` 指定原生编辑器。默认只允许在保留位置出现旧词。
明确要求[替换一遍](../examples/review/README.md#每处原始命中只替换一次)时，
可信宿主可以提前展示所有预计剩余的位置，并逐一核对回执。

**从 0.22.0 起可按编号审批。** 先确认配套程序支持 [两步示例](#approve-numbered-files-on-windows)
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
   回滚或重试。输出中断时，核查所有授权文件并按需从备份恢复。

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
