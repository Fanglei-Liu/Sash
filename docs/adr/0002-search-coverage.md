# 2. Keep file selection, text decoding and verification together

Accepted · 2026-12-13

## Problem

A migration touches a tracked workflow, a legacy configuration file and a
new source file. An agent searches for the old name, edits the first two
files and asks whether any references remain. A second search can produce
a convincing zero by omitting the workflow, decoding the configuration
incorrectly, or ignoring the new file.

## Decision

Save the query with its original selection and decoding rules. Reapply
those rules to the current tree on verification. Keep additions visible
and mark missing evidence explicitly.

| Question | Evidence to retain | Condition that needs attention |
| --- | --- | --- |
| Which files were in scope? | Workspace identity, scope and literal path filters | A path disappears, resolves ambiguously or becomes unreadable. |
| What did a match mean? | Literal, encoding overrides, original byte range and content hash | The bytes conflict with the declared encoding or changed during verification. |
| What did the caller see? | Page size, retained hits and display limits | A page was clipped or an old excerpt is stale. |
| What can be concluded? | Witnesses, coverage and the requested assertion | Zero observed hits alone cannot establish absence. |

### Selection

A tracked query reads working-tree bytes, even when a different version
is staged. A working query includes non-ignored additions. Both retain
dot paths. An explicit directory walk has its own exclusions. Changing
these rules starts a new observation. If an earlier budget stop prevents
reconstruction of membership, narrow the query and establish a fresh baseline.

### Text coordinates

Keep original byte positions for a program applying edits. Report
one-based lines and Unicode scalar columns for a person reading a file.
For example, the character `中` occupies two bytes in GBK and three in
UTF-8. In `中OLD` the match begins at column 2 in both files, but at byte
offset 2 or 3 respectively. Decode strictly and attach the encoding to
each hit. A conflicting BOM or invalid sequence leaves a coverage gap.

### Evidence across requests

The CLI and read-only MCP tools share the same observations. A request for
page two must keep showing the original matches after an edit. The client
can compare hashes or request fresh content before acting. A verification
takes a new observation and preserves the original ID for comparison.

A confirmed hit disproves absence despite an unread file. A zero with that
same unread file stays unknown. Complete coverage and zero hits establish
absence only within the selected scope and observation interval.

## Consequences

Re-enumeration and a second content read cost time. They also detect
same-length edits with a restored timestamp. They cannot make a moving
working tree atomic. File counts cannot identify a semantic rename or a
logical move within the same file.

The [mixed-encoding demo](../demo.md), [development cases](../../evals/README.md)
and [verification tests](../../tests/verification.rs) exercise these decisions.
