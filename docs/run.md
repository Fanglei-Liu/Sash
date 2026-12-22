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
starts a process. A byte read returns up to `--length` bytes (1 to 65536,
default 4096). Its `hex` field represents the original bytes. The text
preview decodes as UTF-8 with replacement and carries a `lossy` flag. Read
at `next_offset` while it is non-null. A last retained page can be truncated.
Check `complete` for that stream before drawing conclusions.

**A complete stream can span several pages.** When a saved run has
retained bytes outside the preview, `run` prints the next read before
either stream. JSON includes `resume_offsets` in this case. Each entry
is the first unshown retained byte for that stream or null if none
remain. The offset may be the start of a separate tail. Check the
stream's `missing_range` before joining any fragments.

Plain `output` shows the next command above the text, including a
separate tail when one follows a gap. JSON keeps `next_offset` null at
a gap and lists `tail_offset` separately. Offsets, loss information and
text precede the longer hex field. For a split UTF-8 character, recover
the bytes and decode them together. Never print untrusted raw bytes
directly to a terminal.

## Search a saved log

**New in 0.37.0** · Earlier versions of `output` support byte reads only.
If a build failed with a known error code, search both pipes with the ID
from the original run. You can also select just one pipe.

```powershell
sash output $r.id --find TS2322 --ascii-json
sash output $r.id --stream stderr --find '缓存已过期' --json
```

Use a case-sensitive literal of 1 to 4096 UTF-8 bytes. For a leading
hyphen, use `--find=-Werror`. Matches can span a byte page boundary.
A gap or a change of pipe always ends a search region. Invalid bytes in
a preview can display as replacement characters but never create matches.
When there is more saved output to read, the CLI also prints
a search example before the previews (`search_hint` in JSON).

- `total` and `counts` cover all non-overlapping matches in retained bytes.
  A page shows up to three per pipe, stdout first. While `has_more` is true,
  repeat the same search with `--page 2`, then `--page 3` and so on.
- Each hit gives the original zero-based byte `offset` and `length`.
  The line preview can be shorter than the match. Check `clipped` and
  `lossy`. To recover bytes, make a separate `output` read with the same
  stream and offset. Omit `--find` for `--offset`, `--length` or `--raw`.
- `code` is the original child status. The search exits 0 when the selected
  streams were fully captured, input was delivered and the command exited,
  even for a nonzero child code. A saved hit gives `found`. Only a complete
  zero gives `not_found`. On incomplete evidence the search exits 2, reports
  `found` or `unknown` and lists capture details under `streams`.
  Invalid options, an unavailable page or a missing record give exit 3.

### Review lines outside a known pattern

If the error code is unknown but most lines
follow a predictable format, use `--exclude-lines` instead of `--find`.
For example, if a normal line looks like `step 42 completed`, try

```powershell
sash output $r.id --exclude-lines 'step [0-9]+ completed' --ascii-json
```

This drops only complete UTF-8 lines that match the **entire** Rust
regular expression. A line ending in `completed with warnings` stays
visible. The expression can use 1 to 4096 UTF-8 bytes on a single line.
Keep it narrow. An overbroad rule can hide an error. Windows PowerShell
5.1 and Legacy argument passing can remove embedded double quotes. If
quoting is uncertain, read the raw bytes before drawing conclusions.

The `output_lines` result counts `excluded` lines and remaining `counts`
per stream. `total` includes every remaining line or fragment, even
on later pages. Read `hits` and advance with `--page` as above.
Byte offsets and lengths omit the LF or CRLF terminator. The preview
is limited to 240 bytes. Check `clipped` before quoting a long line.
Invalid UTF-8, control characters other than tab, and partial lines
at the edges of a gap stay visible. Each row distinguishes `partial`
and `invalid_utf8` from loss in its preview.

The outcome is `remaining` if anything survives the filter. A zero
is `unknown` on incomplete input, capture or execution. Otherwise,
`no_remaining_lines` means the filter left nothing to review. Check
the child status separately. The original record remains available.

## Choose the argument source

Use positional arguments for simple, already quoted values. If a PowerShell
step needs to preserve empty strings, embedded quotes, JSON or a trailing
backslash, pass the entire argument array through a pipe in one call.
Keep the authorized executable path explicit. The following example
requires Sash 0.6 or later.

```powershell
$python = (Get-Command -CommandType Application python.exe | Select-Object -First 1).Source
& {
    $OutputEncoding = [Text.UTF8Encoding]::new($true)
    $items = @('-I', '-c', 'import sys,json; print(json.dumps(sys.argv[1:]))', '', '{"key":"a b"}', '中文', '-Clinker-flavor=ld.lld')
    ConvertTo-Json -InputObject $items -Compress | sash run --args-stdin --no-store --json -- $python
}
```

The local block restores the caller's output encoding. On Windows the
argument pipe requires a UTF-8 BOM. The setting above writes that prefix.
An ASCII pipe can replace characters with `?` and still produce valid JSON.
Sash rejects a missing prefix before launching the child. It accepts
consecutive leading UTF-8 preambles on a pipe, observed with Windows
PowerShell 5.1 on a hosted runner. A BOM inside a quoted string remains
part of the argument. A BOM cannot recover text already damaged upstream.

Both JSON sources accept one array of strings up to 1 MiB including the
prefix and trailing line ending. Review the **entire** pipeline and all
values with the host's usual approvals. Never feed untrusted output to
this option. The child sees EOF on stdin by default. To send live input,
use a trusted JSON file for the arguments and add `--stdin`. From 0.14.0
you can also use `--args-stdin` with [stored stdout](#send-saved-stdout-as-bytes).

```powershell
$items = @('-I', '-c', 'import sys; print(repr(sys.argv[1:]))', '', '{"key":"a b"}', '中文')
ConvertTo-Json -InputObject $items -Compress | Out-File -LiteralPath .\arguments.json -Encoding UTF8 -NoClobber
sash run --args-file .\arguments.json --no-store -- $python
```

Use an unused path for the example. The UTF-8 JSON file may have a BOM.
In a PowerShell 7.7 test on Windows, an unquoted `-Clinker-flavor=ld.lld`
reached the program as two arguments, `-Clinker-flavor=ld` and `.lld`.
Quoting it or including it as a JSON string preserved one argument.
Choose just one argument source. When passing a script,
supply the approved interpreter's absolute path and its normal file argument
explicitly. On Windows, direct `.bat` and `.cmd` execution is rejected. A
program with a custom argument parser may interpret the native command
line differently. Sash cannot repair an argument changed before startup.

The [Windows check](../scripts/shell-smoke.ps1) passes the same array
through each route to Python. On one Windows x64 machine with Python 3.9.7,
the 12 values included an empty string, nested quotes, a trailing backslash,
Chinese text and a compiler switch. Ratios count received arguments.

| Shell | Direct | Positional via Sash | JSON file | JSON pipe |
| --- | ---: | ---: | ---: | ---: |
| Windows PowerShell 5.1 | 2/12 | 2/12 | 12/12 | 12/12 |
| PowerShell 7.7, Windows mode | 12/12 | 12/12 | 12/12 | 12/12 |
| PowerShell 7.7, Legacy mode | 11/12 | 11/12 | 12/12 | 12/12 |

Every 12/12 result also matched the original values in order. The
short arrays had corrupted contents. This one argument set illustrates
a transport difference. It does not measure retry frequency or speed.

The [independent command check](../evals/shell_handoff.py) isolates
individual failure modes. On the same Windows machine with Sash 0.6.0,
all 12 direct Python invocations exited successfully. Windows PowerShell
5.1 changed four argument lists involving an empty value, JSON, inline
code or a directory with spaces and a trailing backslash. PowerShell 7.7
in Windows mode preserved all 12. The Sash pipe preserved all 12 in both
shells. For simple arguments that already arrive intact, direct invocation
avoids the extra process.

## When Windows PowerShell cannot find a built-in command

If `Get-FileHash` or `Expand-Archive` works in Windows PowerShell 5.1
but disappears when you start it through Sash from PowerShell 7, check
the module search path. PowerShell 7 [adjusts the path for a direct
launch](https://learn.microsoft.com/en-us/powershell/module/microsoft.powershell.core/about/about_psmodulepath?view=powershell-7.5).
An intermediate process can pass PowerShell 7 module directories on to
5.1. Even with `-NoProfile`, module loading can fail.

For a task that needs only built-in commands, try this lookup with a
trusted Sash installation and the system copy of Windows PowerShell.
`Get-Command` can load modules, so use trusted module locations.
The empty override applies to the child and its descendants. Your terminal
keeps its own module path.

```powershell
$winPS = Join-Path $env:SystemRoot 'System32\WindowsPowerShell\v1.0\powershell.exe'
$check = 'Get-Command Get-FileHash,Expand-Archive -ErrorAction Stop | Select-Object Name,Version'
sash run --no-store --ascii-json --env 'PSModulePath=' -- $winPS -NoProfile -NonInteractive -Command $check
```

Check that `cli_exit` and `code` are both 0 and that both command names
appear in `stdout.preview`. To compare,
omit `--env 'PSModulePath='` from this probe. If only the override succeeds,
use it for the approved 5.1 command after checking its module requirements.
Custom module locations may be lost. Avoid changing the machine or user
environment. Check for side effects before retrying a failed task.

### Windows PowerShell 找不到内置命令

从 PowerShell 7 经 Sash 启动 Windows PowerShell 5.1 时，子进程可能继承
7 的模块路径，导致 `Get-FileHash` 或 `Expand-Archive` 加载失败。
`-NoProfile` 也可能遇到这个问题。`Get-Command` 可能自动加载模块，
请使用可信的模块目录。检查 `cli_exit` 和 `code` 均为 0 且 `stdout.preview`
中有两个命令名。去掉 `--env 'PSModulePath='` 可做对照。

如果只有加上该选项才能成功，先确认任务无需自定义模块路径，再为获批的
5.1 命令加上它。空值仅传给子进程及其后代，当前终端的设置保持不变。
原任务若可能已写入，请先核查现场。

## Send saved stdout as bytes

In 0.14.0 or later, when a command already produced the data, use
`run --stdin-from ID` to give a **new, explicitly approved** program its
complete stdout. The producer does not run again. This avoids sending
its bytes through a shell text pipeline. Review the source, saved input
and receiver first. Never feed untrusted bytes to an interpreter or any
program that treats input as instructions. This option is CLI-only.

For example, send all 256 byte values to a digest program. The second
invocation uses the saved ID and checks what the receiver actually read.

```powershell
$python = (Get-Command -CommandType Application python.exe | Select-Object -First 1).Source
$src = sash run --ascii-json -- $python -I -S -c 'import sys; sys.stdout.buffer.write(bytes(range(256)))' | ConvertFrom-Json
if ($LASTEXITCODE -ne 0 -or !$src.id -or !$src.stdout.complete) { throw 'Inspect source run.' }
$dst = sash run --stdin-from $src.id --no-store --ascii-json -- $python -I -S -c 'import hashlib,sys; print(hashlib.sha256(sys.stdin.buffer.read()).hexdigest())' | ConvertFrom-Json
if ($LASTEXITCODE -ne 0 -or !$dst.stdin_complete -or $dst.stdout.preview.Trim() -cne $dst.stdin_source.sha256) { throw 'Check receiver.' }
$dst.stdin_source
```

- Start both commands in the same workspace. A saved successful run ID
  is required, with complete input delivery and intact stdout. The limits
  are 256 KiB by default and 1 MiB maximum. A clipped preview is fine if
  the retained stream is complete. A missing record, timeout, nonzero
  exit, gap or inconsistent byte count prevents receiver launch (exit 3).
- The CLI returns `stdin_source` with the source ID, stream, byte count
  and SHA-256. Only stdout is forwarded, including any original BOM or
  NUL. Empty stdout delivers EOF. Stderr stays separate. The input ID
  refers to an earlier observation and cannot establish freshness.
- `--stdin` and `--stdin-from` are mutually exclusive. The receiver's
  `--no-store` skips saving its own run. The original plaintext record
  still exists. Do not store secret data to use this feature.
- `stdin_complete` confirms that the pipe accepted the bytes. Only the
  receiver can confirm how much it read. If the child exits zero after
  an incomplete write from a saved record, Sash reports exit 2 and leaves
  the native `code` at zero. Check for side effects before retrying.

Since 0.37.0 the same exit rule applies to live `--stdin`.
On 0.36.0 a child that closes its input early can still give Sash exit 0.
Check `stdin_complete` even when both output streams are complete.

For a live connection between two native commands, PowerShell 7.4 and
later [preserve the byte stream](https://learn.microsoft.com/en-us/powershell/module/microsoft.powershell.core/about/about_pipelines?view=powershell-7.5#using-native-commands-in-the-pipeline).
Use a direct pipe when it already works and no saved result is needed.
See the [Windows transport checks](../evals/README.md#native-byte-transport).

## Status and limits

- The native child exit is `code`. Windows also reports the unsigned
  `windows_exit_code`. Sash exits 0 for child zero, 1 for nonzero, 2 for
  timeout or missing status and 3 for a Sash error. An actual child exit
  124 is distinct from timeout. See the [incomplete input case](#send-saved-stdout-as-bytes)
  above. A process status alone cannot certify tests.
- Windows launches the child suspended and resumes it only after assigning
  a kill-on-close Job Object. Timeout includes descendants. A parent may
  already have returned a code when the job times out. A host that disallows
  job assignment causes launch to fail. Unix builds can terminate only the
  immediate child. Descendants can outlive it and keep pipes open.
- The execution timer defaults to 120 seconds. It starts after the input is
  collected. Cancellation allows another 500 ms for pipe draining. Startup,
  operating system calls and result storage can extend total wall time.
- `--stdin` reads up to 8 MiB of bytes. Without an input source the child sees EOF.
  `stdin_complete` means the pipe accepted the bytes. `--cwd` changes the
  child's directory and repeatable `--env NAME=VALUE` overlays its environment.
- Each output retains its first 256 KiB by default. Adjust the prefix with
  `--keep-bytes`. Later bytes are drained and counted. The first preview shows at most
  2,048 bytes per stream. Pages return 1 to 65,536 bytes. `--raw` writes
  exact bytes to a binary pipe or file. Use a binary-safe receiving program.
  Choose one of raw bytes or JSON. Through 0.12.0, putting a JSON flag
  before `output` could still emit raw bytes when mixed with `--raw`.
  The fixed CLI rejects both orders before reading the page.
- Saved stdout and stderr can contain secrets. Records share the [local
  plaintext store](cli.md) with search results. Use `--no-store` to avoid
  saving and check `storage_error` before attempting retrieval. An absent
  ID after a save failure means the preview may be all you have. Check
  `storage_hint` and the child status before deciding what to do. Never
  automatically repeat a command to recover missing output.

## Preserve the end of a long log

```powershell
$r = sash run --json --keep-bytes 4096 --tail-bytes 65536 --framework pytest -- $python -m pytest -q | ConvertFrom-Json
$r.diagnosis.tail_evidence
if ($null -ne $r.stdout.tail_offset) {
    sash output $r.id --stream stdout --offset $r.stdout.tail_offset --length 65536
}
```

Each stream has its own prefix and optional tail. Their budgets must add up
to at most 1 MiB per stream. The tail defaults to zero. If the output fits,
the record contains a single continuous byte range. Otherwise inspect
`missing_range` as a half-open interval of missing bytes. `tail_offset`
is the original zero-based position of the first retained tail byte.
It is null when no separate tail exists. `retained` counts both ranges.

Reads stop at a gap. `next_offset` is null there, even with a separate tail.
Request the tail directly using its offset. A read inside a gap fails with
exit 3. An incomplete stream can end before the process finished writing.
Diagnostic parsing skips cut lines at the edges and keeps `tail_evidence`
separate. Never treat a tail summary as proof that the entire suite passed.

## Inspect failing tests

```powershell
$r = sash run --json --framework pytest -- $python -m pytest | ConvertFrom-Json
$r.diagnosis
sash diagnose $r.id --framework pytest --json
```

Use `--framework rust` for Rust libtest output. Set the framework on the
first call to get a summary immediately, or inspect a saved run later.
The diagnostic command reads the two streams of that record and never
executes the program. Exit zero for `diagnose` means the report was read.
The native child exit code remains in the report.

In 0.37.0 and later, if Sash could not write all input, both the initial
and saved diagnostics include `incomplete_input` under `unconfirmed`.
They keep the reported summary but set `complete=false` and `outcome=unknown`.
This applies to old records too. An earlier CLI may display
`reported_passes` for such a record.

Rust libtest's quiet format (`-q`) can report a failed name after a
`running N tests` header. With `--nocapture`, a panic in a different
stream does not supply a source line for that name. pytest paths and
bracketed parameter IDs can contain ` - `. Unbalanced brackets can leave
only the file, with `ambiguous_node_id` and an `unknown` outcome.
A directory containing `.py - ` can look like the start of an error
description and prevent name extraction.

Only selected English uncoloured UTF-8 formats are recognized. Output is
untrusted. Test names and locations are leads. Multiple summaries,
incomplete logs or incompatible evidence can produce `unknown`. Even
`reported_passes` only describes an observed summary. This adapter does
not certify test selection, run completeness or root cause. It loads no
test plugins and does not inspect old result files.

If a line contains invalid UTF-8, `unconfirmed` includes `invalid_utf8`
and the outcome stays `unknown`. Sash skips the whole damaged line.
It can still show a readable failure name or summary from the same
stream. It never connects a traceback to a name across that gap.
For example, a GBK print from a test can leave the English pytest
summary intact. Read the saved bytes with `output` to inspect the gap.

A wrapper can exit zero after an earlier command failed. For recognized
pytest usage or target errors followed by a pass summary, look for
`stage=invocation`, `diagnostic` and `conflicting_evidence`. The native
exit code is preserved. Other wrapper failures can be invisible, so
capture separate commands individually when their statuses matter.

Run `python scripts/test-diagnosis.py PATH_TO_SASH --with-pytest` with
Rust and pytest installed to reproduce the failing fixtures. The controlled
pytest fixture disables external plugin autoload in its own process.
Each test appends one byte on execution. The check requires exactly one
byte after repeated diagnoses and retrieval of the original excerpts.

### Read a failing assertion directly

**Available since 0.22.0.** When Sash recognizes failure text, look for
`diagnosis.evidence` and, after a gap, `diagnosis.tail_evidence.evidence`.
Each excerpt quotes a contiguous range of the original UTF-8 stream.
For example, a Rust panic can include the location, assertion and both
compared values. Compiler errors can include the following source position.
pytest messages can include the adjacent file and line, even when several
tests failed in the same file. The separate `failures` list still leaves
ambiguous line numbers unset.

Starting in 0.23.0, a pytest `--tb=short` assertion can keep three
consecutive lines together in one `pytest_message`. For example,

```text
test_invoice.py:8: in test_invoice
    assert actual == wanted
E   assert 40091 == 40062
```

With `--tb=line`, a single line such as
`test_invoice.py:8: assert 40091 == 40062` can also be quoted.
Both formats work with [focused capture](#focus-on-failures-inside-a-long-log).
The 0.22.0 download may miss these locations. The parser looks for plain
UTF-8 output with a positive Python line number and a recognizable
assertion. Colors, custom formatting or a cut line
can prevent recognition. Sash does not change pytest arguments.

From 0.27.0, Sash can also retain exception locations
in those two formats. The 0.26.0 download can miss them. For example,
the short form can show a lookup that failed without a literal `raise`.

```text
test_cache.py:3: in test_get
    row['id']
E   KeyError: 'id'
```

The one-line equivalent can read `test_cache.py:3: KeyError: 'id'`.
Sash looks for a simple ASCII name starting with a capital and ending in
`Error`, followed by a colon, a space and a nonempty message. It considers
up to three such excerpts per stream in each retained section, using the
space left after ordinary messages and assertions. A short frame may
extend an existing `E` line back to the location. These excerpts cannot
change the verdict or resolve ambiguous test names. A gap still makes
the diagnosis inconclusive.

Use the saved ID from the previous example to check an excerpt.

```powershell
$quotes = @($r.diagnosis.evidence) + @($r.diagnosis.tail_evidence.evidence)
foreach ($q in $quotes) {
    if ($null -eq $q) { continue }
    $q.text
    if ($r.id) {
        sash output $r.id --stream $q.stream --offset $q.offset --length $q.length --json
    }
}
```

`offset` starts at byte zero of that pipe. `length` counts original bytes,
including internal line endings. Use `--raw` instead of `--json` for a
binary destination. Human output escapes control characters. When a saved
ID is missing, only the immediate reply is available. Avoid exposing
sensitive assertions to the caller.

Each retained section can show up to three examples per kind and stream
within 1,024 bytes per kind. Each example is at most 768 bytes. Sash skips
unreadable or oversized rows and never joins text across them, a capture
gap or two pipes. A test can print misleading text. The examples do not
change the verdict or prove which test produced a message.

### Focus on failures inside a long log

**Available since 0.22.0.** Add `--focus` to an authorized `run` with
`--framework pytest` or `--framework rust` if the useful error might
fall between the prefix and tail. Sash inspects both pipes while the
child runs, without changing its arguments. This example budgets 6 KiB
of source bytes per pipe. Increase the prefix or tail if you need more
of the surrounding log.

```powershell
$r = sash run --json --framework pytest --focus --keep-bytes 2048 --tail-bytes 2048 -- $python -m pytest -q | ConvertFrom-Json
$r.diagnosis
foreach ($q in $r.diagnosis.focus_evidence) {
    if ($r.id) {
        sash output $r.id --stream $q.stream --offset $q.offset --length $q.length --json
    }
}
```

- Allow 2,048 **additional** bytes per pipe for recognized messages.
  Prefix, tail and this reservation together must fit within 1 MiB.
  The limit counts source bytes. Storage metadata and JSON take extra space.
  The collector checks complete, newline-terminated rows. Very long, damaged,
  late or unrecognized messages can still be lost. Reading a saved run cannot
  restore bytes that were never captured.
- The collector may retain sensitive text from the middle of a log. It drops
  extra ranges on an observed zero exit. For a failed or interrupted command,
  `diagnosis.focus_evidence` holds the extra excerpts for the chosen framework.
  Also check the regular and tail excerpts. Once a report with excerpts has
  been saved, `previews_omitted` is true and `resume_offsets` points to the
  first retained byte on each available pipe. Unsaved replies keep previews.
- Read `focus_ranges` and `missing_ranges` when present. Positions are
  half-open offsets in the original pipe. A quote crossing a cut can move
  the split between the prefix, quote and tail. Each retained byte counts
  once. `missing_range` names only the first gap. Follow `next_offset` for
  contiguous bytes. At a gap use `next_range` for the next available range,
  or `tail_offset` on ordinary two-range records. No read crosses a gap.
- A visible assertion can coexist with an `unknown` outcome. Inspect both
  pipes, the process status and all gaps. The optional excerpts do not
  make an incomplete stream eligible for `--stdin-from`.

A pytest summary can show the same
`ERROR test_order.py::test_total` for setup and teardown. With
`--framework pytest --focus`, look for an underlined heading such as
`___ ERROR at teardown of test_total ___` in `diagnosis.focus_evidence`.
Sash keeps collection, setup and teardown headings in spare
`pytest_failure` slots after the failure names. The heading is a
verbatim clue. It does not attach a stage to a specific error across
a gap. The 0.32.0 download can miss these headings in the middle.

## 中文速查

**0.37.0 起**　用 `sash output $r.id --find TS2322 --ascii-json` 在同一工作区查找已保存的两路输出，
不会重新执行原命令。0.36.0 下载版只支持按字节读。用 `--stream stderr` 可只查标准错误。
按区分大小写的 UTF-8 字面量搜索，长度为 1 至 4096 字节。可以跨页，不能跨缺口或跨流。
每路每页最多显示三处，`total` 统计保留范围内所有不重叠的匹配。若 `has_more` 为真，
原查询加 `--page 2` 继续。预览可能截短，按命中的流和字节偏移另行读取原文。

看 `code` 判断原程序的退出码。搜索完整时退出 0，只有这时才能将零命中判为 `not_found`。
记录有缺口、命令超时、缺少退出状态或输入未写完时退出 2，命中返回 `found`，
零命中返回 `unknown`。参数错误、页码越界或记录不可用时退出 3。

**0.37.0 起**　错误码未知时，可按已核对的正常格式筛选。例如
`sash output $r.id --exclude-lines 'step [0-9]+ completed' --ascii-json`
只排除整行匹配该正则的完整 UTF-8 文本，不会排除末尾多了警告的行。缺口相邻的残行、
无效 UTF-8、含制表符以外控制字符的行都保留。查看各路排除数 `excluded`、剩余数
`counts` 和 `has_more`。偏移和长度不含 LF 或 CRLF，预览最多 240 字节。
模式过宽可能隐藏错误，过滤后为空不能证明命令成功。旧版 PowerShell 可能丢掉参数中的
双引号，不确定时请读取原始字节。每次按 `--length` 读取 1 到 65536 字节。

`run` 仅限本地命令行，继承调用方权限。先核对程序和全部参数，保留宿主审批和隔离。
传入绝对程序路径，复杂参数可用 UTF-8 JSON 数组文件。`--stdin` 显式转发输入。
从 0.6 版起，可用上面的 PowerShell 代码块和 `--args-stdin` 直接传参数数组。
在 Windows 下须用带 BOM 的 UTF-8，避免默认 ASCII 管道把中文变成问号。
整条管道及参数都要经过宿主审批。参数占用标准输入，不能与 `--stdin`、
`--args-file` 或额外的位置参数混用。子程序也需要实时输入时请用参数文件。
0.14.0 起还支持 [`sash run --stdin-from ID`](#send-saved-stdout-as-bytes)，把同一工作区
已成功运行并完整保留的标准输出按原始字节交给另一个明确授权的程序。可以和
`--args-stdin` 同用。原程序不会重跑。记录缺失、超时、非零退出、输入未写完或输出有缺口时，
接收程序不会启动。只转交标准输出，上限 1 MiB。请先检查内容和接收程序，切勿把
不可信数据交给会执行输入的程序。`stdin_source` 给出来源、长度和 SHA-256。
`stdin_complete` 只确认写入管道，实际读取量须由接收程序核对。转交不完整且子程序
退出码为零时，Sash 以 2 退出。原结果仍以明文保存。

**0.37.0 起**　上述退出规则也适用于实时 `--stdin`。输入未写完时，即时诊断和
对旧记录的 `diagnose` 复查都保留摘要，列出 `incomplete_input`，返回
`complete=false` 和 `outcome=unknown`。0.36.0 的实时输入可能仍以 0 退出并显示
`reported_passes`，请另查原回执中的 `stdin_complete`。

`output` 按原编号和字节位置取回，不会重跑。双路输出分别保留、计数和标记截断。
完整保留的输出也可能有多页。若已保存的输出还有未展示的字节，`run` 会在预览前显示
续读命令，JSON 的 `resume_offsets` 分别给出两路未显示内容的起点。普通 `output`
在正文前提示下一页或缺口后的尾段。JSON 在缺口处保留空的 `next_offset`，
尾段另看 `tail_offset`。遇到跨页字符时先取回原始字节，再合并解码。
退出码、超时、输出是否完整、屏幕是否展示完整需要分开判断。日志默认明文保存，
处理敏感输出时使用 `--no-store`。
使用 `--framework pytest` 或 `--framework rust` 查看此次测试输出中的失败阶段和位置。
Rust 的 `-q` 输出若保留了测试数量标题，也能提取失败名称。使用 `--nocapture`
时，若 panic 和名称分属不同的输出流，Sash 不会推断行号。pytest 路径和参数
标识内的 ` - ` 会保留。方括号不配对时可能只返回文件，标记 `ambiguous_node_id`
并将结果设为 `unknown`。目录名内的 `.py - ` 可能与错误说明的开头混淆，导致名称缺失。
`diagnose` 只读旧记录。日志可能被截断或包含误导信息，不能仅凭摘要认定整套测试通过。
遇到无法按 UTF-8 解码的行时，结果为 `unknown`，并标记 `invalid_utf8`。
仍可查看完整行中的失败名称和摘要。Sash 不会跨过坏行推断失败位置。
安装 Rust 和 pytest 后，可用 `python scripts/test-diagnosis.py PATH_TO_SASH --with-pytest`
复现这些测试。每次执行测试都会向计数文件追加一个字节。重复诊断并取回原始摘录后，
文件仍须只有一个字节。
当 pytest 参数或目标错误与通过摘要同时出现时，查看 `diagnostic` 和
`conflicting_evidence`。外层脚本的退出码可能只代表最后一条命令。
可用 `--tail-bytes` 额外保留日志末尾，每路首尾预算合计最多 1 MiB。
`missing_range` 表示未保留的半开字节区间。使用 `tail_offset` 读取末尾，
读取操作不会越过缺口。末尾的失败线索单列在 `diagnosis.tail_evidence` 中。

0.22.0 起在 `diagnosis.evidence` 中提供可定位的失败原文。分开保留的末尾摘录见
`diagnosis.tail_evidence.evidence`。例如 Rust 断言可同时显示两项数值。
用[上面的命令](#read-a-failing-assertion-directly)按编号、流、字节偏移和长度复查。
每段每路同类摘录至多三处，共 1,024 字节，单处至多 768 字节。摘录可能包含敏感
或误导信息，不能据此推断多条异常间的归属，也不能改变整体结论。未保存时无法回读。

从 0.23.0 起，可把 pytest 的 `--tb=short` 源位置、缩进的断言源码和紧随其后的
`E   assert` 消息合在同一段原文里。`--tb=line` 的单行断言也能保留行号。
两种格式均适用于下方的 `--focus` 摘录。
0.22.0 下载版可能漏掉这两种位置。只识别连续的 UTF-8 明文、正行号和可识别的
断言。带颜色的输出、自定义格式或被截断的行可能无法识别。Sash 不会改写测试参数。

从 0.27.0 起，两种格式也能保留部分异常的位置，例如
`test_cache.py:3: KeyError: 'id'`。0.26.0 下载版可能漏掉这些行号。
异常名须为大写字母开头、以 `Error` 结尾的简单 ASCII 标识符，冒号和空格后有非空消息。
短回溯的位置、缩进源码和 `E` 行必须连续。先保留原有消息和断言，再用剩余预算
补充位置。摘录不改变诊断结论，同一文件中的多个失败仍不会被强行分配行号。

当失败信息可能埋在长日志中间时，0.22.0 起可在运行前加
[`--framework pytest --focus` 或 `--framework rust --focus`](#focus-on-failures-inside-a-long-log)。
每路额外预留 2,048 字节，连同首尾总预算至多 1 MiB，不含封装开销。中段可能含敏感原文。
退出码为零时丢弃额外摘录。识别不到、行太长或超出限额仍可能漏掉信息。
中段线索见 `diagnosis.focus_evidence`。有摘录且已保存时省略普通预览，按
`resume_offsets` 从各路首个可读位置取回。查看 `focus_ranges` 与 `missing_ranges`
了解各段，`missing_range` 仅表示第一处缺口。连续读取看 `next_offset`，
跨缺口另用 `next_range`。有诊断线索不代表结果完整。

pytest 准备和清理失败时，摘要可能同为 `ERROR test_order.py::test_total`。
使用 `--framework pytest --focus` 时，可在 `diagnosis.focus_evidence` 中查看
`___ ERROR at teardown of test_total ___` 这样的标题。保留失败标识后，若
`pytest_failure` 仍有空位和字节额度，再摘录收集、准备和清理阶段的标题。
标题仅供定位，不能跨日志缺口把阶段归到某个错误上。0.32.0 下载件可能漏掉中段标题。
