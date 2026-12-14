# 10. Resolve file numbers against a single original review

Accepted · 2026-12-15

## Problem

Copying every full Git path back into a Windows command makes it easy
to transpose a filename, damage quotes or select the wrong exception.
A display number can identify a path only while the mapping remains fixed.

## Decision

Make [numbered approval](../edit-host.md#approve-numbered-files-on-windows)
opt-in. Keep the path spelling and the existing Node and Python interfaces.
Only a complete numbered CLI review with OLD hits and usable baselines
gets the versioned record. Its ID binds the query, original hits and
scope to one workspace. Every path with OLD has a stable number, even
when the caller later protects every hit in that file.

The caller reviews the entire mapping, exception lines and invocation
before granting permission. The read-only library returns two independent
pieces of evidence, the expanded selection and the result of a fresh
plan. The [Windows writer](../../examples/sash-edit/windows/mod.rs)
must compare the entire target set, literals, count, scope and exceptions
before opening targets. Recheck the saved hits even for an edit without
exceptions. Retain the [original checks](0008-windows-writer.md) and
the paths and positions in the final receipt.

## Limits

A number has no meaning across reviews. An ordinary saved search,
an incomplete review and a post-edit receipt cannot supply the numbered
mapping. Older clients cannot open the new record format. Keep state
private and use the same build throughout. A valid but unintended choice
of protected rows still needs a human or trusted host to catch it.
The tests exercise the actual authorization boundary and do not measure
developer time.
