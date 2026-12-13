# Changelog

## 0.3.0 · 2026-12-13

- Add local-only native execution, explicit JSON argument arrays, byte-range
  output retrieval and Windows process-tree cancellation on timeout.
- Inspect retained pytest and Rust logs without repeating the test command.
- Require Rust 1.100 or newer for the Windows process API.

## 0.2.0 · 2026-12-13

- Preserve unknown scope membership after an earlier scan budget stop.
  Surface ambiguous Windows Git paths and retain stale-page warnings on large replies.

- Add a [read-only MCP server](docs/mcp.md) with a fixed workspace and four tools.
- Batch reads include per-file gaps, continuation lines and SHA-256 hashes.
- Use `sash guide` or `sash guide --lang zh` for built-in examples.
- Verify stdio behavior against the extracted release archive. Rust 1.88 or newer
  is required to build the MCP adapter from source.

## 0.1.0 · 2026-12-13

- Check native argument, pipe and exit status handling with `doctor`.
- Find literals across tracked, working and directory scopes. Preserve byte
  offsets, context and explicit gaps for mixed UTF-8, UTF-16 and GBK content.
- Read frozen pages with `show` and repeat queries with `verify` after edits.
- Add the [offline comparison](docs/comparison.md) and [Windows guide](docs/install.md).
