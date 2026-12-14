# 3. Verify a selection from the first search

Accepted · 2026-12-14

## Problem

An agent sees a version under three package names in a lockfile.
It needs the search result to decide which two lines to leave alone.
Saving the choice with another search repeats the work and can silently
move the starting point to a newer copy of the file.

## Decision

Let callers choose exceptions from the original line numbers for one
exact check. Keep the earlier option of saving the choice up front for
callers who need to bind the plan before editing. Both paths leave
writing, approvals and recovery to the host.

[ast-grep's interactive workflow](https://ast-grep.github.io/guide/tooling-overview.html)
shows how to review individual matches. [Git apply](https://git-scm.com/docs/git-apply)
can check whether a patch applies and can reverse its direction. For
Sash the input is a saved search, and a successful check must also
account for the unchanged bytes in the selected files.

Require the saved OLD occurrences and their original byte offsets.
On the stable second read, reverse only the expected intervals of
each partly protected file. Check the reconstructed bytes against the
original SHA-256, then project the ordinary selective replacement forward
and compare the resulting digest. Existing NEW text stays untouched.
Files with every occurrence protected must retain their original digest.
Other files use the existing projection. The index check stays independent.

## Consequences

No new stored format or extra copy of the original file is needed on disk.
The temporary reconstruction costs memory and CPU on selected files.
Missing offsets, GBK OLD matches and predeclared exceptions rule out
the shortcut. A one-time choice proves the bytes match the supplied
selection. It cannot prove when the caller decided on those exceptions
or whether the chosen packages were the right ones.

## Amendment · 2026-12-14 · Reversible GBK matches

In the original implementation every GBK match ruled out a later line
choice. For example, the euro sign can be stored as either a single
byte or a pair. Re-encoding OLD after the edit cannot distinguish them.

During the existing projection compare the encoded OLD with each
matched interval in the untouched file. Record a positive flag only
when the complete projection succeeds and every interval agrees. This
does not require copying any additional original text into the cache.
Absent evidence, including on earlier records, disables the shortcut.
This flag only permits trying the selection. It never substitutes for
checking the reconstructed digest and replaying the forward projection.

The [regressions](../../tests/verify_selection.rs) include mixed spellings
inside and outside the matched intervals, changing their order with the
same decoded content and length, and a record missing the new field.
