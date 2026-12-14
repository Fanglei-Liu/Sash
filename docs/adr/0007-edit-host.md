# 7. Keep the editor separate from the read-only tools

Accepted · 2026-12-14

## Problem

A [byte plan](0006-byte-plans.md) can describe every edit, yet a host
still needs to reconstruct and verify the bytes. Rewriting a program for
each migration consumes a model response and invites errors with UTF-16
offsets, GBK trail bytes, staged entries and protected lines.

## Decision

Offer a separate [Python host](../edit-host.md) using only the standard
library and the public CLI. Neither a saved ID nor a query grants write
permission. Require a matching pair of literals, scope, exact count and
literal file list. The caller must review the original search and
authorize the individual invocation. No automatic integration with an
agent's configuration or approval policy.

The host obtains a fresh plan against that ID, holds untruncated file
handles, validates the full batch, checks original bytes again before each
write and syncs the result. It runs exact verification with the same
selection and the repository-wide index check. Keep the authorizing ID
and failure phase visible even if a long response is clipped.

## Alternatives and limits

Existing editors remain suitable for interactive changes. A
[Git patch](../../evals/README.md#git-patches-and-line-endings) can
succeed with different working bytes under conversion rules. Renaming a
temporary file over a target can replace its identity and metadata.
In-place writing keeps the original file identity but risks partial
changes. Use a quiet, recoverable copy. No retry or rollback is safe to
assume. Detection of links and identity changes supplements the host
sandbox. It cannot isolate a checkout from simultaneous mutation.

Python startup and the fresh plan are extra work. Whether a shorter
command saves time depends on generation, review and execution together.
