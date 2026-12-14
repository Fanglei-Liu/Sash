# 8. Run one reviewed Windows edit in a separate process

Accepted · 2026-12-14

## Problem

The [Python host](0007-edit-host.md) starts an interpreter and launches
the CLI once for planning and once for verification. On small Windows
checkouts, these process launches and the exchange of full JSON documents
can take longer than writing the selected bytes.

## Decision

Offer [a Windows example](../../examples/sash-edit/main.rs) built from
source using the same library as the CLI. Keep the initial read and the
approval boundary. The caller grants write access to a single invocation
with a saved ID, literals, scope, count, exceptions and explicit file list.
The process calls `replacement_plan`, checks the approved intervals and
target identities, writes through existing handles and calls
`edit_receipt`. Its output fits the existing host's receipt checker.

The example never grants permission, launches the Python editor or
registers a tool. The CLI and MCP do not invoke it. Shipping a second
executable in a release requires a separate packaging decision.
[ADR 9](0009-package-windows-writer.md) records that decision for 0.21.0.

## Which work stays

A user can change files while considering a proposal. A clean search
cannot authorize skipping the fresh plan. Checking only target files
would miss changes elsewhere in the selected scope. Checking only the
index would miss changes in untracked membership. Retain both reads and
the closing Git listing during planning and verification. Keep saved
observations and all actual remaining OLD positions, including matches
introduced by NEW.

The host independently checks byte ranges, decoding boundaries and
output hashes. In-place writes preserve file identity but can leave
partial edits. File IDs, path spelling, link checks and sharing modes
reduce mistakes in a quiet checkout. They do not isolate hostile writers.
A missing reply, timeout or incomplete receipt calls for inspection.
Never fall back to another editor automatically.

## Limits

Only private, backed-up checkouts on supported fixed local drives are
eligible. The caller supplies process limits and a trusted Git environment.
The [integration tests](../../examples/review/writer.test.cjs) include
staged and unstaged drift, mixed encodings, hard links and a failed receipt
after a successful write. A process timing comparison on development
examples cannot establish the completion time for an agent.
