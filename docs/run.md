# Native runs and saved output

`run` is a local CLI operation. It starts the exact authorized program with
the caller's permissions and inherited environment. Keep host approval and
sandboxing around the **entire** invocation. Review the executable, argument
file, working directory, inputs and any scripts first. There is no command
tool on the MCP server.

## One run, several reads

```powershell
$python = (Get-Command -CommandType Application python.exe | Select-Object -First 1).Source
$r = sash run --json --timeout-ms 30000 --keep-bytes 262144 -- $python --version | ConvertFrom-Json
$r.code
$r.stdout
sash output $r.id --stream stdout --offset 0 --length 256 --json
```

Start Sash from the same directory to read that result. `output` never
starts a process. Its `hex` field represents the original bytes. The text
preview decodes as UTF-8 with replacement and carries a `lossy` flag. Read
at `next_offset` while it is non-null. A last retained page can be truncated.
Check `complete` for that stream before drawing conclusions.

To avoid the calling shell's interpretation of argument values, put the
argument array alone in a trusted JSON file. Keep the executable explicit.

```powershell
$items = @('-I', '-c', 'import sys; print(repr(sys.argv[1:]))', '', '{"key":"a b"}', '中文')
ConvertTo-Json -InputObject $items -Compress | Set-Content -LiteralPath .\arguments.json -Encoding UTF8 -NoClobber
sash run --args-file .\arguments.json --no-store -- $python
```

Use an unused path for the example. The UTF-8 JSON file may have a BOM.
Do not combine it with positional child arguments. When passing a script,
supply the approved interpreter's absolute path and its normal file argument
explicitly. On Windows, direct `.bat` and `.cmd` execution is rejected. A
program with a custom argument parser may interpret the native command
line differently. Sash cannot repair an argument changed before startup.

## Status and limits

- The native child exit is `code`. Windows also reports the unsigned
  `windows_exit_code`. Sash exits 0 for child zero, 1 for nonzero, 2 for
  timeout or missing status and 3 for a Sash error. An actual child exit
  124 is distinct from timeout. A process status alone cannot certify tests.
- Windows launches the child suspended and resumes it only after assigning
  a kill-on-close Job Object. Timeout includes descendants. A parent may
  already have returned a code when the job times out. A host that disallows
  job assignment causes launch to fail. Unix builds can terminate only the
  immediate child. Descendants can outlive it and keep pipes open.
- The execution timer defaults to 120 seconds. It starts after the input is
  collected. Cancellation allows another 500 ms for pipe draining. Startup,
  operating system calls and result storage can extend total wall time.
- `--stdin` reads up to 8 MiB of bytes. Otherwise the child sees EOF.
  `stdin_complete` means the pipe accepted the bytes. `--cwd` changes the
  child's directory and repeatable `--env NAME=VALUE` overlays its environment.
- Each output retains its first 256 KiB by default, adjustable from 0 to
  1 MiB. Later bytes are drained and counted. The first preview shows at most
  2,048 bytes per stream. Pages return 1 to 65,536 bytes. `--raw` writes
  exact bytes to a binary pipe or file. Use a binary-safe receiving program.
- Saved stdout and stderr can contain secrets. Records share the [local
  plaintext store](cli.md) with search results. Use `--no-store` to avoid
  saving and check `storage_error` before attempting retrieval.

## 中文速查

`run` 仅限本地命令行，继承调用方权限。先核对程序和全部参数，保留宿主审批和隔离。
传入绝对程序路径，复杂参数可用 UTF-8 JSON 数组文件。`--stdin` 显式转发输入。
`output` 按原编号和字节位置取回，不会重跑。双路输出分别保留、计数和标记截断。
退出码、超时、输出是否完整、屏幕是否展示完整需要分开判断。日志默认明文保存，
处理敏感输出时使用 `--no-store`。
