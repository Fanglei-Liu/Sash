# 11. Check several literal changes against one original

Accepted · 2026-12-15

## Problem

Two exact checks can pass while a rename goes wrong. Starting from
`A B`, replacing A with B and then B with C gives `C C`. A caller
targeting only the original matches expected `B C`. On a swap, even a
no-op can have the correct counts.

## Decision

Use [explicit ordered pairs](../cli.md#verify-several-renames-together)
in the CLI and the read-only MCP search. Preserve independent counts for
every term, including a name occurring as both a source and a target.
Merge the next source interval from each rule in original byte order.
Keep rows apply to every source on that original line. Reject overlaps
between active rules without guessing longest match or rule priority.

Project the file hash from original bytes and encoded replacement bytes.
Refuse an entire file of canceling edits. Apply shared projection limits
and preserve all scope and staging checks. Wrap the snapshot in
`simultaneous_v1` so older readers cannot reinterpret the rules. Final
positions identify the source pattern as well as path and coordinates.

## Consequences

The [regression cases](../../tests/pairs.rs) include a source appearing
only in a second file and a chain that leaves a valid source name behind.
Only exact byte equality establishes the requested outcome. The check
cannot establish how the editor reached it. Ordinary multi-pattern searches
retain their original behavior. This decision introduces no write operation
or grant of permission. Later work added [deferred line choices](../cli.md#choose-exceptions-from-a-paired-review)
and a [separate Windows writer approval](../edit-host.md#apply-simultaneous-renames-on-windows)
for complete paired reviews. A single-pair approval cannot authorize a batch.

For [numbered batches](../edit-host.md#approve-a-batch-by-file-number),
use the original source groups across all rules. Save that mapping in
`numbered_pairs_v1` so earlier readers reject it. Keep the original
paired record format for ordinary reviews and receipt IDs. Apply the
[numbering rules](0010-numbered-windows-selection.md) before a fresh
comparison of all source hits, projected bytes and staged entries.
