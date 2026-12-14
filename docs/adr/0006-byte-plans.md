# 6. Plan byte-preserving replacements at the Git root

Accepted · 2026-12-14

## Problem

A host can use full search hits to edit a small file. In a large
migration that means fetching many pages and converting replacement
text for each encoding. A complete search may retain only the first
2,048 locations. Replacing a byte sequence without decoding it first
can also change the second byte of an unrelated GBK character.

## Alternatives

The [ripgrep guide](https://github.com/BurntSushi/ripgrep/blob/master/GUIDE.md)
describes previewing replacements in search output.
[sd](https://github.com/chmln/sd) supports previews and in-place edits.
[Git apply](https://git-scm.com/docs/git-apply) checks patch applicability
and normally rejects a patch when a hunk fails. A successfully applied
patch can still leave [different working bytes](../../evals/README.md#git-patches-and-line-endings)
under Git conversion rules. An index-aware apply can also be unsuitable
for a file whose staged and working contents already differ.

## Decision

Offer an opt-in CLI plan while keeping edits under the host's control.
Emit each original half-open byte range from the same decoded match
that feeds the expected SHA-256. Encode NEW once per target in the
reply. Copy all unrelated byte spans unchanged in the digest, including
the original BOM. Check the first four projected bytes for a new or
conflicting BOM, even across span boundaries.

Use the existing second read, inventory and repository-wide staging
checks. A saved search must still match in full. A first-call plan
saves its own search for later verification. Return no ranges when
any required check fails. Bound output separately from the hit cache
and account for unchanged files in the projected scan size.

## Consequences

For [many pages](../../evals/README.md#collecting-byte-ranges),
a host can obtain the edit coordinates in one process. On small inputs
the second read and inventory may cost more than returning hits. The
plan omits context needed for judgment. Use full hits if deciding which
lines to change. Keep the [same baseline](../cli.md#plan-literal-edits)
for verification. A plan cannot protect against later writes, guarantee
stable ignore rules or recover a partial edit. No project writer or MCP
method is added.
