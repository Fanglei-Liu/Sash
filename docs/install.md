# Windows x64 preview · 安装与卸载

Download the ZIP and `SHA256SUMS` from the same [release](https://github.com/Fanglei-Liu/Sash/releases).
The executable is unsigned. From a clean download directory, verify the hash
before extracting. If the GitHub CLI is available, also verify the build origin
using `gh attestation verify $zip --repo Fanglei-Liu/Sash`.

从[同一版本](https://github.com/Fanglei-Liu/Sash/releases)下载 ZIP 和 `SHA256SUMS`。
程序尚未做 Windows 代码签名。先核对哈希，再解压到一个新目录。可选用 GitHub CLI 核验构建来源。

```powershell
$zip = 'sash-0.20.0-windows-x86_64.zip'
$line = Get-Content -LiteralPath .\SHA256SUMS | Where-Object { $_.EndsWith("  $zip") }
if (!$line -or (Get-FileHash -Algorithm SHA256 -LiteralPath $zip).Hash -ne $line.Split(' ')[0]) { throw 'Checksum mismatch' }
Expand-Archive -LiteralPath $zip -DestinationPath .\Sash-0.20.0
$env:Path = "$(Resolve-Path .\Sash-0.20.0);$env:Path"
sash doctor --lang zh
```

This changes PATH in the current shell only. For a non-UTF-8 pipe into
`ConvertFrom-Json`, use [`--ascii-json`](cli.md#reading-an-observation).
It leaves the shell configuration alone. Check `Get-Command sash` if an alias wins.
Git scopes use [Git on PATH or an explicit executable](cli.md#select-a-git-executable). Directory scans need no Git installation.
Fixed-commit searches require Git 2.45 or newer.

上述 PATH 只在当前会话生效。若 PowerShell 管道按非 UTF-8 编码读回 JSON，
可直接用 `sash read '文档.txt' --ascii-json | ConvertFrom-Json`，无需修改终端配置。
这只保护 JSON 回传，传给子进程的参数仍需单独核对。Git 范围默认使用 PATH 中的 Git，也可[指定程序](cli.md#select-a-git-executable)。
固定提交搜索需要 Git 2.45 或更高版本。

The ZIP includes an optional [Python editor](edit-host.md) next to
`sash.exe`. Keep both outside the project in a trusted directory.
The script writes files. Use it only after reviewing the instructions,
with a backup and an isolated Python 3.9+ interpreter. The CLI and MCP
do not run this script or require Python.

压缩包中的 `sash-edit.py` 是可选的[编辑脚本](edit-host.md#中文)，会实际写入文件。
将它和 `sash.exe` 放在项目以外的可信目录。阅读使用条件、备份并审批后，
用隔离模式运行 Python 3.9 或更新版本。命令行与 MCP 本身都不需要 Python。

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

Keep versioned directories side by side and point a new terminal at the
preferred version. Close that terminal to undo PATH changes. Delete the
extracted directory to uninstall. Stored plaintext excerpts live separately.
Review the [state paths](cli.md) before discarding them. No service is installed.

将新旧版本解压到不同目录，按需选择可执行文件。关闭终端即可撤销会话 PATH 变动。
删除解压目录可卸载。保存的查询和原文片段位于独立的[状态目录](cli.md)，请按需清理。

## From source · 源码构建

Use a stable Rust toolchain with a working native linker. Windows CI uses
x86_64 MSVC. Linux and macOS run the shared checks from source.
Use an explicit path to avoid a collision with a pre-existing `sash` utility.

```sh
cargo build --release --locked
cargo test --locked
```
