# 5. Read selected lines against a saved search

Accepted · 2026-12-14

## Problem

A search points to a function in one file, an example far below it and
a GBK setting in another file. The host needs different lines from each
location. By the time it asks, one file may have changed. A compact hit
can omit the digest needed to check for this change.

## Decision

Use the existing CLI and read-only MCP reader. [bat](https://github.com/sharkdp/bat)
demonstrates line-range selection and the [MCP filesystem server](https://github.com/modelcontextprotocol/servers/tree/main/src/filesystem)
batches several files. Sash attaches line numbers and an optional
encoding to each request. With a search ID, it inherits the original
decoding rules and compares the full-file hash before returning any
text for that path. A path with an unresolved issue cannot supply
trusted bytes, even if a first-pass digest exists.

Keep each requested path literal. Normalize relative components and
Windows separators, without folding case. Open each distinct name once,
decode per encoding and return items in request order. Limit each
intermediate range to the text budget and then divide the shared
allowance in request order. This preserves duplicates and complete lines
when requests for different files are interleaved.

## Consequences

The user can request just the relevant lines without another search.
The reader still reads the complete file for the digest. Guarding a read
adds a local record lookup. A guarded reply establishes a match only
for the requested files when each was read. It cannot detect subsequent
writes or ensure other files still match. Use the original search ID for
[verification](../cli.md#track-the-old-and-new-names-together).
