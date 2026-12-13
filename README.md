# Sash

[简体中文](README.zh-CN.md) · [Design](docs/adr/0001-evidence.md) · [Progress](docs/PROGRESS.md)

A Windows-first toolkit for coding agents.

When you rename a setting, did you get every reference? A search can find a
match, skip a file and still produce a plausible answer. Sash aims to keep
these facts separate and check the same scope again after an edit.

The first milestone is a native Rust CLI for working-tree searches with
explicit coverage, original byte positions and repeatable checks. Planned
follow-ups include a read-only MCP server and recoverable command output.

**Project status** · Initial development. No stable release yet.
See the [decision record](docs/adr/0001-evidence.md) for what a check can prove.

## License

[MIT](LICENSE)
