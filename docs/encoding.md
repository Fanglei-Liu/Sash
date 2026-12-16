# Select the decoding scope explicitly

A file filter such as `-g '*.ini'` selects matching names at any depth.
Encoding rules match paths relative to the starting directory. Give the
decoder a recursive pattern when the encoding applies at every depth.

```powershell
sash find OLD --also NEW -g '*.ini' --encoding '**/*.ini=gbk' --json
```

For GBK files at the root and automatic decoding elsewhere, specify the
fallback first. The last matching encoding rule wins.

```powershell
sash find OLD --also NEW -g '*.ini' --encoding '**/*.ini=auto' --encoding '*.ini=gbk' --json
```

The read-only MCP equivalent uses `globs` and `encoding` arrays. For
example, pass `"globs":["*.ini"],"encoding":["**/*.ini=gbk"]`.

## Require UTF-8

By default, a UTF-16 BOM selects UTF-16. To require UTF-8 for every
selected CSV file, give `find` a pattern and encoding together.

```powershell
sash find OLD --path src --suffix .csv --encoding '**/*.csv=utf-8' --ascii-json
```

For a literal directory, replace the encoding option with
`--encoding-path src=utf-8`. In `sash_find` use `"encoding":["**/*.csv=utf-8"]`
or `"encoding_paths":["src=utf-8"]`. Both rules accept a UTF-8 BOM.
A UTF-16 BOM or invalid UTF-8 leaves coverage incomplete.

### Check files without OLD

Since 0.34.1, a successful CLI or read-only MCP review
can include `text_check` when at least one selected file has no OLD
hits. Look under `proposal` in a combined CLI reply. For example, a
review of four files with OLD in three can include

```json
{"text_check":{"strictly_decoded":{"utf-8":4},"nul_free":true,"without_old":1}}
```

The decoder counts cover **all** selected files. They add up to
`files_read`. Empty files count toward `without_old`. A file containing
only NEW qualifies only if it has no source matches. For example,
`topic.v2` still matches `topic`. With simultaneous rules, a hit on any
source term puts the file in the review rows. `nul_free` refers to decoded U+0000.
UTF-16 can contain zero bytes without a decoded NUL.

Check the actual scope, filters and encoding rules. For a complete
review with the expected selection and strict UTF-8 throughout, the
example already answers whether every selected file decoded as UTF-8
without NUL. It gives no list of unmatched paths or staged changes.
The decoder used cannot establish the intended encoding of ambiguous
bytes. A text check cannot authorize an edit or turn an unavailable
preview into a valid plan. Inspect the rows and get approval before any write.

The 0.34.0 download and saved pages lack this field. MCP and CLI
`--page-bytes` can omit it to fit the review and requested text.
Never infer an encoding from a missing summary. Stop on incomplete
coverage or a truncated response.

### Check automatic decoding during review

Since 0.33.2, a successful `find --review` or MCP `sash_find` review reports
`auto_utf16_without_hits` when at least one file was automatically
decoded as UTF-16 and had no OLD matches. In a combined CLI reply look
under `proposal`. This count adds no paths and excludes files with
a fixed decoder and files already shown in the review rows.
An existing scope warning takes priority over the `auto_utf16` hint.

For example, one CSV contains OLD in UTF-8 and a second CSV uses UTF-16
with no OLD. The hit rows show just the first file. If the task requires
UTF-8 throughout, enforce that condition from the first review with
`--encoding-path src=utf-8` for the selected directory. Stop on incomplete
coverage. A missing count cannot certify UTF-8. The 0.33.1 download lacks
the field, and explicit encodings can also select other decoders.

## Literal files and directories

In 0.19.0 or later, use an exact path for a known encoding. This example
searches all selected INI files under `services`. It uses GBK under
`services/legacy` and automatic decoding for the other INI files.

```powershell
sash find OLD --also NEW --path services --suffix .ini --encoding-path services/legacy=gbk --review --ascii-json
```

- The path is relative to the starting directory even with `--path`.
  It selects a decoder within the search. It never adds files.
- Matching is case-sensitive and stops at a path boundary. `legacy` has
  no effect on `legacy2`. In `--encoding-path 'data/[A]=1.ini=gbk'` the
  brackets and first equals sign are part of the file name.
- Specify up to 64 separate files or directories. Overlaps, the root,
  parent traversal and mixing with `--encoding` are rejected. Use
  `--encoding '**/*.ini=gbk'` for a pattern covering every level.
- If a path matches no candidate, expect `encoding_path_unmatched`.
  Check spelling, Git scope and file filters. Until resolved, coverage
  is incomplete. Observed hits cannot confirm presence or absence.
  `read --if-unchanged` with this ID returns no text.
  A recheck includes newly selected files under the same directory.
- Inspect `query.encoding_paths` and the returned files before editing.
  Use 0.19.0 or later for these IDs across CLI and MCP. Readers that
  ignore a decoder could interpret the same bytes as different text,
  so older versions reject the record.

## Current-directory prefixes

For a new search Sash removes `.` components from encoding patterns.
For example, `./src/./*.ini=gbk` becomes `src/*.ini=gbk`. On Windows,
`.\src\*.ini=gbk` gives the same result. Use forward slashes for
portability. The returned `query.encoding` and saved search both use
the normalized pattern. Rule order and case still matter.
`./*.ini=gbk` has the same nested-file guard as `*.ini=gbk`.

Use a file pattern, not an absolute path or a trailing slash. Parent
directories, empty components, colons and backslashes outside Windows
are rejected. `--encoding` takes a glob. A directory name alone does
not assign an encoding to its contents. Check `query.encoding` before
editing. Do not rely on a successful decode to establish the right codec.

**Upgrading from 0.18.0 or earlier.** These versions can miss a match
when a rule contains `./`, then incorrectly confirm absence. A saved
rule that would change or fail path normalization needs a fresh search.
`show` returns the historical page with `complete: false`, exit 2 and
`encoding_rule_requires_new_search`. Content verification, byte plans
and `read --if-unchanged` reject this ID. A standalone staging check
can still compare index entries. If an edit already ran, inspect the
original and current bytes before deciding what to do. Do not replay it.

## Multibyte filenames

The file selection and the decoding rule can fail to match independently.
For example, `-g '*.csv'` can include `周末.csv` while
`--encoding '??.csv=gbk'` skips that name. Each question mark matches
one UTF-8 byte. The file can fall back to UTF-8 and still decode cleanly.
The bytes `C2 A9` then appear as © and a search for 漏 returns zero.

For one known GBK file, start a new search with both literal paths.
Check every intended file before editing.

```powershell
sash find 漏 --path 周末.csv --encoding-path 周末.csv=gbk --ascii-json
```

In MCP use `paths` and `encoding_paths`. For multiple files, repeat the
literal paths or select the intended directory and suffix. Avoid broadening
a write just to make a pattern match.

## Why a file can be unverified

The bytes `C2 A9` encode 漏 in GBK and © in UTF-8. Neither interpretation
causes a decoding error. An implicit fallback could miss a reference and
still report a complete search.

Starting in 0.8.0, a nested file with no matching encoding rule gets
`encoding_scope_ambiguous` if a bare wildcard override such as `*.ini=gbk`
would match just its filename. This excludes the file from confirmed
counts. Other readable files still contribute. The ambiguity blocks a
clean absence or replacement claim. A confirmed counterexample still
refutes absence. A literal root-relative rule like `app.ini=gbk` does
not trigger this check.

Review the intended paths and codecs, then start a new search. A saved
query always reuses the original rules. Existing pages remain historical.
Older readers reject newly saved queries with bare wildcard encoding
overrides so they cannot silently skip this check.

## 中文

文件筛选和编码规则中的 `?` 匹配一个 UTF-8 字节，方括号字符组也按字节匹配。
例如 `??.csv` 会选中 `ab.csv`，但“周末”占六个字节，所以会漏掉 `周末.csv`。
即使 `-g '*.csv'` 选中了文件，`--encoding '??.csv=gbk'` 也可能没有选中它。
0.33.1 的 `byte_glob` 提示不改变范围。已知文件编码时，按[上例](#multibyte-filenames)
用 `--path` 和 `--encoding-path` 重新查询，核对全部目标后再审批。
只读 MCP 使用 `paths` 和 `encoding_paths`。

默认模式遇到 UTF-16 BOM 会按 UTF-16 解码。如果要求所选 CSV 全部使用 UTF-8，
请用 `sash find OLD --path src --suffix .csv --encoding '**/*.csv=utf-8' --ascii-json`。
按目录指定时，将编码选项换成 `--encoding-path src=utf-8`。
在 `sash_find` 中用 `"encoding":["**/*.csv=utf-8"]` 或 `"encoding_paths":["src=utf-8"]`。
两种规则都接受 UTF-8 BOM。遇到 UTF-16 BOM 或非法 UTF-8 时，核查范围不完整。

从 0.34.1 起，若有文件没有命中旧词，审阅可附带 [`text_check`](#check-files-without-old)。
`strictly_decoded` 按实际解码器统计所有入选文件，总数应为 `files_read`。
`without_old` 是没有旧词的文件数，`nul_free` 指解码后的文本没有 U+0000。
组合回复查看 `proposal`。容量紧张时可省略摘要，不能凭字段缺失推断编码。

从 0.33.2 起，CLI 和只读 MCP 审阅成功时，若存在自动识别为 UTF-16 且未命中旧词的文件，
会用 `auto_utf16_without_hits` 报告数量。组合回复看 `proposal` 内的同名字段。
已列出命中行或显式指定 UTF-16 的文件不计入。已有范围提示时优先保留原提示。
0.33.1 下载版尚无此字段。不能根据字段缺失或命中行的编码推断全部文件都符合 UTF-8。
有严格要求时从第一次审阅就指定编码，范围不完整时停止写入。

从 0.19.0 起，`--suffix .ini` 按后缀递归选文件。
`--encoding-path 'services/legacy=gbk'` 只为已选文件中的该目录及其子目录指定编码。
路径始终从起始目录算起，区分大小写，按完整路径段匹配。
文件名中的方括号和最后一个等号前的等号都按原样处理。
最多指定 64 个互不重叠的文件或目录，不能与 `--encoding` 混用。
遇到 `encoding_path_unmatched`，请核对拼写、Git 范围和文件筛选条件。
此时无法确认已清零，条件读取也不会给出正文。旧版无法读取带有新编码路径的记录。

0.18.0 及更早版本中，编码规则里出现 `./` 时，可能漏掉真实命中并错误确认不存在。
新版查询会去掉独立的 `.` 路径段，Windows 下也会把反斜线转为正斜线。
例如 `.\src\*.ini=gbk` 会保存为 `src/*.ini=gbk`。请核对返回的 `query.encoding`。
规则区分大小写。在 `--encoding` 中仅写目录名不能指定整个子树的编码。
遇到 `encoding_rule_requires_new_search` 时，旧页仅供查阅，内容复查需要新查询。
旧的独立暂存核对仍可使用。若之前已经写入，请先比对原始内容，不要重复执行。

文件筛选 `-g '*.ini'` 会递归匹配同后缀文件。编码规则从起始目录匹配。
所有层级都用 GBK 时，写 `--encoding '**/*.ini=gbk'`。仅根目录用 GBK 时，
先写 `--encoding '**/*.ini=auto'`，再写 `--encoding '*.ini=gbk'`。

字节 `C2 A9` 在 GBK 中是“漏”，在 UTF-8 中是“©”。两种解码都能成功。
遇到 `encoding_scope_ambiguous` 时，先核对文件路径和实际编码，再用明确的
规则重新查询。未核实的文件可能仍有旧名，不能据此确认替换完成。
