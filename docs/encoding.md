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

文件筛选 `-g '*.ini'` 会递归匹配同后缀文件。编码规则从起始目录匹配。
所有层级都用 GBK 时，写 `--encoding '**/*.ini=gbk'`。仅根目录用 GBK 时，
先写 `--encoding '**/*.ini=auto'`，再写 `--encoding '*.ini=gbk'`。

字节 `C2 A9` 在 GBK 中是“漏”，在 UTF-8 中是“©”。两种解码都能成功。
遇到 `encoding_scope_ambiguous` 时，先核对文件路径和实际编码，再用明确的
规则重新查询。未核实的文件可能仍有旧名，不能据此确认替换完成。
