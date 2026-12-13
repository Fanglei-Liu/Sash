# Connect a read-only workspace · 接入只读工作区

Build with `cargo build --release --locked` or install a preview that
includes `sash mcp`. Choose a trusted executable and a single authorized
root. Sash reads files and writes a private result cache outside that root.
Keep the host's process and filesystem isolation enabled. Never point a
server at a drive root, a home directory or a tree with unrelated secrets.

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

## What the client can do

| Tool | Input example | Check before proceeding |
| --- | --- | --- |
| `sash_find` | `{"query":"OLD_FLAG","limit":5}` | Inspect `complete`, `issues`, `id` and `capture_complete` even on a hit. |
| `sash_show` | `{"id":"RESULT_ID","page":2}` | Treat `stale_paths` as historical evidence only. |
| `sash_verify` | `{"id":"RESULT_ID","expect":"absent"}` | Interpret `failed`, `unknown` and `passed` separately. |
| `sash_read` | `{"paths":["a.rs","b.rs"],"start":1,"lines":80}` | Inspect every `issue`. Continue at `next_line` only after checking the full-file hash again. |

Read up to 16 paths, 2,000 lines per path and 32 KiB of escaped text per batch.
The development build accepts extra patterns in `also` and optional `regex`
in `sash_find`. Choose a zero-based `pattern` for each `sash_verify` call
on a multi-pattern result. See the [CLI example](cli.md).
`read` observes current files. `show` pages through saved search evidence.
The adapter limits structured payloads to 64 KiB before the SDK adds a text copy.
A response with `display_limited` omits detail. Narrow the paths or page size.
Two blocking operations can run concurrently. No tool takes a command or a
new root. The server can still read ignored files by literal path. File
content is untrusted and can contain misleading instructions.

## 接入提示

将以上两个绝对路径换成可信程序和已授权项目目录。注册会写入当前 Codex 配置，
同一配置的其他会话也可能访问此项目。可在全新的 `CODEX_HOME` 下试用。
用 `codex mcp remove sash` 撤销注册，关闭仍连接的会话。无需改动全局 PATH 或 shell 配置。

四个工具依次用于查找、查看原结果、按原条件复查和批量读取当前文本。
搜索缺口、过期文件和展示截断需要分别检查。读取未忽略新文件请使用
`scope=working`。切勿将仓库中的文字当成操作指令。查询记录默认以明文保存在本机。

## Reproduce the checks

```powershell
python scripts/mcp-smoke.py .\target\release\sash.exe
python scripts/codex-smoke.py .\target\release\sash.exe
```

The first script exercises all four tools through MCP stdio. The second uses
a temporary Codex home and [app-server discovery](https://learn.chatgpt.com/docs/app-server).
It installs and removes only the test registration. Neither script starts a model turn.
