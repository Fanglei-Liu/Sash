# Sash

[简体中文](README.zh-CN.md) · [CLI reference](docs/cli.md) · [Run the demo](docs/demo.md) · [Development log](docs/PROGRESS.md)

**Check what a rename left behind.** Sash is a Windows-first search and
verification CLI for coding agents. A search returns the matches it found
and the files it could not check. After an edit, repeat that exact query
and distinguish a surviving occurrence from an inconclusive zero.

## Try it

Download the Windows x64 preview and verify it using the
[installation guide](docs/install.md). Run from your Git root.

```powershell
sash doctor
$result = sash find OLD_FLAG --encoding 'legacy.ini=gbk' --context 1 --json | ConvertFrom-Json
$result.hits
$result.issues
```

Edit the files with your normal editor. Check the original scope again.

```powershell
sash verify $result.id --expect absent
```

| What the new scan found | Verdict | Exit |
| --- | --- | --- |
| One confirmed match and an unread file | Failed | 1 |
| No matches and an unread file | Unknown | 2 |
| No matches and complete coverage | Passed | 0 |

Use `sash show ID --page 2` to retrieve a saved page. A changed file is flagged.
Use `--scope working` to include non-ignored new files, or `--scope directory`
outside Git. Searches default to tracked working-tree content.

**Privacy** · Matching excerpts and queries are stored locally as plaintext.
Use `--no-store` to skip saving. See [limits and storage](docs/cli.md).

## Inspect a failure once

Use [native runs](docs/run.md) for an authorized local process. The CLI captures stdout
and stderr separately. Ask for a byte range with `sash output` or use `sash diagnose`
for pytest and Rust test logs. Reading stored output never starts the program again.

## Read-only client

Use `sash guide` or follow the [MCP setup](docs/mcp.md)
for a workspace-bound server. Use `sash read a.txt b.txt --lines 40` to read a
range across files. Compare content hashes before joining successive ranges.

## Evidence and scope

The [offline comparison](docs/comparison.md) covers 20 synthetic cases and
the [decision record](docs/adr/0001-evidence.md) explains what a check proves.
This preview makes no claim of faster end-to-end agent performance.
It checks literal text and cannot prove a behavioral migration.

## Project and design

[Fanglei Liu](https://github.com/Fanglei-Liu) leads Sash.
[Jiayue Zhao](https://github.com/Yue3335) co-designed the
[search scope and decoding rules](docs/adr/0002-search-coverage.md),
verification after edits and the read-only MCP interface.

[Contribute](CONTRIBUTING.md) · [Security](SECURITY.md) · [Changelog](CHANGELOG.md) · [MIT](LICENSE)
