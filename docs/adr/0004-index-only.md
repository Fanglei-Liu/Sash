# 4. Check staging after an edit was skipped

Accepted · 2026-12-14

## Problem

A task requires a complete search before editing. One file fails decoding.
The agent stops and needs to report whether the staged entries changed.
In two development examples, the agent tried `verify ID --same-index`,
then repeated it with a replacement check for an edit it never made.
That command checks file contents again and can legitimately fail even
when the staged entries stayed unchanged.

## Decision

Accept the staging condition by itself in the CLI and read-only MCP.
Use the saved search's repository-wide digest. Require two matching
current stage listings at the same root using the existing Git discovery
checks. Exclude untracked rows and include entries outside search filters.
Treat a missing digest, warning or unstable observation as unknown.

The response says `worktree_checked=false` and omits coverage and file
results. Never save another observation. Continue rejecting staging
combined with a presence assertion. In particular an explicit
`--expect absent` must be distinguishable from an omitted condition.

## Limits

Staged entries can already differ from HEAD before a task starts.
Checking the saved state preserves that distinction. The comparison
covers names, modes, object IDs and stages at observation time. It cannot
establish that an intermediate change never happened. Only the combined
check can verify both an exact edit and staged entries.
