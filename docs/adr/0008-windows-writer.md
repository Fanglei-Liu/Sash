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
The process obtains a fresh plan, checks the approved intervals and
target identities, writes through existing handles and verifies a fresh
receipt. Its output fits the existing host's receipt checker.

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

## Checking many files in the same directories

On fixed local Windows drives, each file may require several parent
lookups. The [editor path](../../src/scope/parents.rs) can open a bounded
set of parent chains while scanning, rereading and checking the closing
Git inventory. Each pass acquires its own handles and releases them before
the next pass. Searches before approval, read-only plans, CLI verification
and MCP use ordinary path checks. Overlapping read-only Git requests
in a single listing can share a fresh check of the same parent chain.
They hold no directory handles. A failed check clears earlier success
for any pending readers. Content rereads continue checking independently.

During the first scan of a writer plan or receipt, wait for 24 successful
reads in order, each smaller than 64 KiB. This is one full group for each
of six readers. Attempt to hold the directories at most once per scan.
An unavailable handle or a file of at least 64 KiB ends reuse before the
fallback or content read. A read error ends it on delivery. A worker can
reach a large file before the last sample arrives, so the decision to stop
also prevents a later start. Release the handles before checking any paths
beyond the read budget. The [Windows tests](../../src/scope/writer_scan_tests.rs)
exercise these transitions using a directory outside the read budget.

Before holding directories the writer checks the distribution of paths.
It needs at least 64
files, at most 32 runs of sibling names, at least eight files per run on
average and at most eight directories per chain including the checkout
root. Sparse inventories bypass the optimization before any handle
request. A failure to acquire the complete set releases partial chains
and leaves ordinary path validation in force.

List access without delete sharing limits renames of the held directories.
See the [Windows file sharing rules](https://learn.microsoft.com/en-us/windows/win32/api/fileapi/nf-fileapi-createfilew).
Each visit rechecks parent attributes on the held handles and opens
the leaf separately. Cached directory entries cannot establish the
[current NTFS file attributes](https://learn.microsoft.com/en-us/windows/win32/api/fileapi/nf-fileapi-findfirstfilew#remarks).
No file content, stage listing or timestamp is reused to prove a later read.
The stricter checks on write targets remain separate.

## Limits

Only private, backed-up checkouts on supported fixed local drives are
eligible. The caller supplies process limits and a trusted Git environment.
The [integration tests](../../examples/review/writer.test.cjs) include
staged and unstaged drift, mixed encodings, hard links and a failed receipt
after a successful write. A process timing comparison on development
examples cannot establish the completion time for an agent.
